# Research: the runs group

Read on main at ef9168b (2026-12-23), after the kernel group (specs/112),
the turn module (specs/114) and the features group (specs/113) landed.
The review's line numbers were read before those merges; each finding
was checked again against main as it is.

## R1. Where "is this agent busy" is decided today

- **The stored rows**, under the agent's advisory lock
  (`runs::lock_agent`, `pg_advisory_xact_lock(hashtext(agent))`):
  `Kernel::start_chat` takes it and refuses when `busy_background`;
  the scheduler's `start_due` and `start_queued` take it and refuse
  when `busy`.
- **The relay's lock map** (`Relay.locks`, `turn_lock`): a
  `tokio::sync::Mutex` for each agent, held from before the chat's run
  starts until its reply's stream ends. It is what keeps a second chat
  of an agent out: `start_chat` itself only looks for a background run.
  The test stack's chat route (`core/commands.rs`, `test_chat`) calls
  `start_chat` without it.
- **The scheduler's `going` map** (`watch::Sender<HashMap<String,
  Going>>`, `take`, `give_back`, `is_going`, `settled`,
  `settled_after`): one flag an agent, set from the pass until the
  spawned run has ended and posted. It keeps a pass from starting a
  second run for an agent whose first has not yet written its row, and
  the test stack's `test_run_end` waits on its count.
- **The kernel's `way` map** (`Kernel.way`, `way_for`, `make_way`): a
  `Notify` for each agent that the relay fires and a background run's
  `go` waits on. It is edge-triggered: a run that starts just after it
  fired never hears it, which is why the relay fires it again every
  250 ms (`relay/mod.rs`, the `loop` around `start_chat`).

**Decision**: one module, `core/runs/slot.rs`, with one type, `Places`,
held by the kernel. It alone calls `lock_agent`, reads which runs are
in progress and inserts or starts a run's row. The three maps go.

**Rationale**: the stored rows under the lock already decide; the maps
only repeat them, each for one caller. With several background runs an
agent, a flag an agent (`going`) is wrong and a notify an agent (`way`)
must reach several runs; rather than widen three copies, keep one.

**Alternatives considered**: keep the relay's mutex for "one chat at a
time" and move only the scheduler's side: leaves two deciders, and the
test stack's chat route outside both. Keep `going` as a count: still a
second note of what the rows say, lost at a restart.

## R2. One chat at a time without a lock in memory

A chat's claim (`Places::chat`), in one transaction: take the agent's
lock; count its runs in progress; with none, insert the chat's run.
A second chat therefore finds the first one's run and waits; when that
run ends, it is woken and claims. The order between two waiting chats
is whoever takes the lock first, where the mutex was first come, first
served; a person rarely has two messages to one agent in flight, and
both are answered.

The wait has today's two parts: behind another chat of the agent there
is no limit (the mutex had none); for background runs to stop it is
`Relay.wait_busy` (`run_secs` + 5 s), then `409` with `runs::BUSY`.
`Places::chat` takes the wait as an argument; the test stack's chat
route passes none (it answers `409` at once, as today, and asks nobody
to make way: its harness plays the background run it would stop).

## R3. Making way: a state, not an event

**Decision**: `Places` keeps, for each agent, a `watch::Sender<usize>`:
how many chats are waiting to claim it. A waiting chat holds a guard
that raises it and lowers it when dropped (the chat started, was
refused, or its client went away). A background run's turn is raced
against `Places::gives_way(agent)`, which resolves while the count is
above zero, so a run that begins after the chat started waiting gives
way at once; and a background claim is refused while the count is above
zero. The relay's 250 ms loop has nothing left to repeat.

**Rationale**: it is the only thing kept in memory, and it is exactly
"who is waiting to be woken" (FR-002). Nothing is lost at a restart: a
chat that was waiting is gone with its connection.

**Alternatives considered**: a row for a waiting chat (durable, but a
crash would leave a claim nobody holds, and it would need its own
sweep). `Notify` with `notify_waiters` again (edge-triggered, the bug
the timer papered over).

## R4. Waking a waiter after the end is stored

A waiter woken before the ending transaction commits reads the old
rows, finds the agent still busy and sleeps again with nobody left to
wake it. Today's code avoids this in two places by hand
(`self.decided.notify_waiters()` after `in_tx` returns;
`self.delivered.notify_waiters()` after `tx.commit()`), and a run's end
is written from five places (`end_chat`, `cancel_run`, the scheduler's
`finish`, a feature's `cancel_runs` inside `with_cx`, `cut_off`), every
one through `core/runs/ending.rs`.

**Decision**: the data layer gets one small thing: `Rows::wake(Arc<Notify>)`
keeps a wake-up with the transaction, and `Tx::commit` fires them after
the commit succeeded (a rollback fires none). `ending.rs` registers the
agent's wake-up (and the chats' one, when the run is a chat's) on the
rows it is given, so no caller can forget, and none fires early.

**Rationale**: every ending already passes one module and every commit
one function; joining them needs no caller's care. `data.rs` learns no
more than "a `Notify` to fire on commit".

**Alternatives considered**: notify at each of the five call sites
after its commit (five places to forget, and a feature's `cancel_runs`
commits in `with_cx`, far from the ending). Have endings take the
agent's lock so a woken claimer blocks on it until the commit: works
for claimers, not for `chats_quiet`, which takes no lock; and it would
make a job's cancel wait behind a slow claim. A fallback timer alone:
the race is the common case, not the rare one (the waiter's read is a
round trip sooner than the ender's commit).

## R5. The polling loops, and what replaces each

| Where | Today | Becomes |
|---|---|---|
| `relay/mod.rs`, around `start_chat` | `make_way` and sleep 250 ms | `Places::chat`: woken by the agent's wake-up (R4) |
| `channel.rs`, `chats_quiet` | read all owners' runs every 100 ms | `Places::chats_quiet`: woken by the chats' wake-up (R4) |
| `relay/mod.rs`, the reply's stream | `delivered` or 500 ms, the wait made after the read | `delivered`, armed before each read; a look every `LOOK_AGAIN` |
| `agents/mcp.rs`, `watching` | `delivered` or 500 ms, the same way | the same |

`LOOK_AGAIN` is 2 s (FR-023), one constant in `slot.rs`. The two
`delivered` loops miss wake-ups today because each makes its
`notified()` after it has read; armed before the read
(`Notified::enable`), as `Kernel`'s own wait for an answer does, a
delivery between the read and the wait still wakes it.

**Left as they are**, named by no finding and already woken with the
timer only as a guard: the kernel's wait for a person's answer
(`decided`, 250 ms) and `session_wait` (`back`, 1 s). Listed in the
pull request.

## R6. Several background runs: the claim

`Places::background`, called inside the starter's transaction (the
scheduler's, which then inserts or moves the row):

1. take the agent's lock;
2. refuse if a chat waits (R3);
3. read, for the agent's runs in progress: how many are chats, how many
   are background, and whether one has this run's feature and source;
4. give the place only with no chat, fewer background runs than
   `Settings::runs_at_once`, and no run of the same work.

**The same piece of work** is `(feature, source)` on the run's row. A
job's source says its step is due on every pass (`features/job/source.rs`,
`due` → `advance`), with no look at whether a sitting is in progress;
only one-run-an-agent kept a second sitting from starting. An answer's
follow-up for a job carries the job's feature and source, so it waits
for a sitting in progress, and the next sitting waits for it. A chat's
follow-up (`feature` none, `source` the chat's id) is one at a time for
that chat, which is where its result is posted.

**The limit**: `[gateway.schedules] runs_at_once`, 1 to 8, default 3,
validated with the section's other bounds (`GatewaySettings::validate`),
carried to `kernel::Settings::runs_at_once`. The section is "background
runs and posting their results" already (`run_secs` is there). `sesh up`
refuses a bad value where it refuses the others.

**What else assumed one run an agent**:

- `Kernel::run_in_progress` (the newest running run): the run of a call
  that names none (`agents/mcp.rs`, `run_for`) and of `list_tools`.
  It becomes `runs_in_progress`, and `run_for` takes the one run, or
  refuses with fixed words when there are several (FR-012). The
  runtime names its turn's run on every call (ADR 0078), as does a
  script's capability.
- The scheduler's recovery of a run that broke
  (`recover_runs(true, Some(agent))`) ends every background run of the
  agent. It must end one run: the pass claims the run's row before it
  spawns the run, so the watcher knows which, and `ending::cut_off`
  takes a run where it took an agent.
- `Kernel.slots` (`CALLS_AT_ONCE`, four calls an agent holding a
  connection): unchanged. An agent's runs share the four; a fifth call
  at the same moment is refused as today. Raising it with the limit
  would let one agent hold most of the pool (16). Listed in the pull
  request.
- An agent's session (its browser): R9.
- The model channel: a background purpose waits while any chat is going
  (`chats_quiet`). Unchanged but for R5.
- The fake runtime and the stub answer by agent; nothing in them is
  keyed by "the" run.
- The eval: its harness takes "the oldest background run of the agent
  that waits" (`Handed::take`) and plays one at a time; a second run
  started beside it would run down its limit in the queue. The eval's
  gateway (`eval::eval_gateway`) sets `runs_at_once = 1` (FR-016).

## R7. The agent's runtime and several turns at once (FR-013)

`runtime/src/agent.js`: one Durable Object, `onRequest` for each turn.
workerd interleaves requests at their awaits. Per turn, in the
handler's own locals: the run (`runOf(request.headers)`), the named
tools (`namedOf`), the tool set (`gatewayTools(…, room, run)`, each
tool's `execute` closing over that turn's `run` and `room`), the
prompt, the model stream and its `abortSignal` (the request's own).
Shared between turns: the MCP connection (`this.mcp`, one session, one
discovered tool list) and `this.env`.

Two things are not safe with turns at once:

1. `tools()` connects when no server is registered:
   `if (!this.getMcpServers().servers?.sesh) await this.connect()`.
   Two first turns both see none and both add a server named `sesh`.
2. `gatewayTools`' last resort reconnects (`removeMcpServer`, then
   `connect`) while another turn may be mid-call on the connection.

**Decision**: one in-flight connect for the object: `tools()` awaits a
shared promise (`connected`), made once and cleared if it fails; the
reconnect goes through the same promise, so two turns that both find no
tools reconnect once. The helper lives in `runtime/src/tools.js`
(`once`), pure, and is tested there. The rest needs no change, and is
proven by tests:

- `runtime/test/turns.test.js` (node, the runtime's own modules):
  several tool sets over one fake MCP client, their calls interleaved:
  each call carries its own turn's run in `_meta`, each turn's room is
  its own, `only` keeps each turn to its named tools, and concurrent
  `once` callers share one connect.
- The gateway's side, in `core/agents/tests.rs`: calls that name
  different runs of one agent, made at the same time, are each counted
  and recorded in the run they name.
- A stack step in `household_work_stack` (the real runtime in workerd,
  the real MCP session, the stub model): two schedules of one agent due
  together are both in progress at once and both post, each with its
  own run's calls. It runs in CI.

The gateway's seam to the runtimes (`core/seams/runtime/`) holds no
lock and no state an agent: each turn is its own HTTP request.

## R8. The gate's four copies

| Caller | Before | The call | After | Differs today |
|---|---|---|---|---|
| `mcp.rs` `direct` | `gate_before`, `shut_line` | spawned, watched, cancellable | `gate_after`; `told` de-duplicated; `cut` from the reply's size; reads noted from the whole text | the reference |
| `mcp.rs` `failed` | (its caller's) | | `gate_after` with `line: tool.takes` | |
| `mcp.rs` `execute` | `gate_before` for a script | the executor, watched | `gate_after`; `cut` from size; lines its calls brought merged | `hold: false`; no reads noted (each call notes its own) |
| `call.rs` | `gate_before`, `from_script` | `Kernel::act` | `gate_after`; `line: tool.takes` again on a refusal | `told` not de-duplicated; `cut: false`; reads noted from the result only |
| `scheduler.rs` `look` | `gate_before` | `Kernel::act` under the run's limit | `gate_after` | `hold: true` by hand; nothing noted as read; closed is silently skipped |

**Decision**: `Kernel::gated` in `core/agents/observe.rs`:

```text
gated(agent, run, tool, room, written, make) -> Gated
  make: a future that makes the call: Some(Made) or None (given up)
  Made  { failed, result, told, notices }
  Gated::Closed(line) | NoRecord | Dropped
       | Back { failed, label, lines, result, told, notices, cut }
```

It does, in order: `reserve` (or `Closed` with the shut line, or
`NoRecord`); awaits `make`; `None` is `Dropped` (the place stays as
reserved, as a cancelled call's does today); de-duplicates `told`;
works out `cut` from the size of what the agent will read against
`room` (none where nothing is cut: a script's own call and a look);
notes what the result read, except what the call itself wrote
(`Reads::note_except`), for every caller that is not a script (a
script's calls note their own); builds `Back` by one rule (`asked` from
the result when it did not fail; `line` for a failed call of the tool
that takes long work; `hold` from `Kernel::holds` and never for a
script or a failure); `settle`; the lines. `gate_before`, `gate_after`
and `shut_line` become private to `observe.rs`.

Each caller keeps only what is its own: how the call is made (spawned
and watched, the executor, under a time limit), and how the answer is
written (an MCP text, `/call`'s JSON with `gate`, nothing for a look).

**What changes for an agent**: a script's call drops a repeated `told`
line (kept for the `execute` reply, where the model reads it); a look's
result is noted as read (forgotten when its run ends, and no reply of a
look is checked for links, so nothing observable); nothing else. The
labels, their order, the lines and the counts are untouched (FR-019),
and `observe.rs`'s own tests stay as they are.

## R9. An agent's one browser (FR-015)

`core/sessions.rs`: a session is the agent's (`Live.control` by feature
and agent), and `SessionHandle::wait` (every handler calls it before it
drives the session) waits while the person is in control, up to
`Settings::session_wait` (60 s), then refuses with `IN_CONTROL`.

**Decision**: beside the person's control, `Live` keeps which run last
used each session. `session_wait`, for a call in a run: free when
nobody holds it, when this run does, or when the run that does is no
longer in progress (read from the rows; nothing has to release it);
otherwise it waits on the agent's wake-up (R4) within the same
`session_wait`, then refuses with fixed words of its own (`IN_USE`). A
chat finds it free: every background run ended before the chat
started.

**Rationale**: the hold is as long as a sitting, which is what one run
at a time gave before; between a job's sittings the browser was already
anyone's. The wait holds a database connection (the handler's), so it
stays inside the bound that exists for the person's takeover.

**Alternatives considered** (for the owner, in the pull request): no
hold (two runs act on one page; each sees the other's page as its own);
a wait as long as the run's own limit (kinder to a job, since a sitting
cut short is not a try, but each waiting call holds one of the agent's
four connections for minutes); the scheduler starting no second run
that may use the browser (it cannot know before the run asks).

## R10. The scheduler's two passes

`Scheduler::pass` (production, from `deferred.rs`'s loop): posts what
waits, picks what is due, spawns each run with a watcher that recovers
a run that panicked, returns how many started. `Scheduler::tick`: the
same picking, then waits for every run, posts again, returns `Tick
{started, posted}`. `tick` is called by 127 tests (runs 56, schedule
39, job 32) plus `sessions.rs`, `files/tests.rs` and two places in
`commands.rs` (the test stack's `test_run`, and a test).

**Decision**: `pass` returns `Passed`: how many started, and the
started runs' tasks. `Passed::settled()` waits for them (each has ended
and posted what waited) and gives `Tick`. The gateway's loop drops
`Passed` (a dropped task handle lets the task go on). Tests call
`pass().await.settled().await` where they called `tick().await`;
`test_run` makes the pass and races `settled` against the harness
taking a run, as it raced `tick`. `tick`, `going`, `Going`, `take`,
`give_back`, `is_going`, `settled`, `settled_after` go.

`test_run_end` waited on the agent's settled count. With several runs
an agent that count no longer names a run, so it waits on the run
itself: `Scheduler` keeps a `broadcast` of the ids of the runs it has
settled (a `watch` of the last one could be overwritten by a later run
before it is read); the route subscribes before it gives the reply and
waits for its run's id.

**The pass, restructured** so recovery can name its run: for each piece
of due work, claim (R6) and write the row inside the pass (`claim`),
then spawn `run(row)`. A due run the agent may not do (`may_run`) is
still written `queued` and ended failed at once, as today.

**Rationale**: one pass is finding 9; `settled` is the "test-only way
to wait" the owner agreed to, and it changes nothing about the pass
(the tasks exist either way).

## R11. What stays out

- The job feature and the schedule feature: no change to their code;
  their tests change only where they called `tick` or relied on one
  run an agent.
- `core/runs/turn/`, `ending.rs`'s meaning, `post.rs`: unchanged but
  for the wake-up registered in `ending.rs`.
- The crate move (specs for it are another thread's): this spec keeps
  to `core/runs/`, `core/relay/mod.rs`, `core/agents/`, `core/channel.rs`,
  `core/sessions.rs`, `core/data.rs` (one method), `core/kernel/mod.rs`
  (the `way` map out, `places` in, one setting), `core/commands.rs`
  (the two test routes), `sesh-core` (one setting), `sesh-cli` (the
  eval's gateway, the structure checks, one stack step) and `runtime/`.

## R12. The decision record

ADR 0100 d2 says "One background run per agent and none during that
agent's chat stay, kept by the run's own lock as before." Several at
once amends it; where an agent's place is decided is a rule of the
core's (AGENTS.md "Hard rules" has one for each such place, each held
by `principles.rs`). **ADR 0111**, "An agent's place in a run is
decided in one place, and an agent has several background runs at
once", written in its own task, with its row in `docs/decisions/README.md`
and ADR 0100's row marked amended. No principle of the constitution
changes: nothing about isolation, approval, secrets or what an agent
may reach moves; several runs of one agent are all that agent's, for
that agent's owner.
