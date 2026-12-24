# Implementation Plan: The runs group: one place decides which runs an agent is in, and its jobs run side by side

**Branch**: `claude/project-thread-6kyjm8` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/117-runs-group/spec.md`

## Summary

On main, whether an agent may start a run is decided in three places
that each keep their own note: the stored rows under the agent's lock
(`runs::lock_agent`, `busy`, `busy_background`), the chat relay's lock
map (`Relay.locks`) and the scheduler's `going` map; a fourth map
(`Kernel.way`) carries "make way". The chat waits by asking four times
a second, background model work by asking ten times a second, a reply's
cards twice a second. The gate around a tool call is written out at
four callers. The scheduler has two passes, and the tests drive the one
the gateway does not run. And an agent has one background run at a
time.

This plan:

- adds `core/runs/slot.rs` (`Places`), the one module that takes the
  agent's lock, reads which runs are in progress and gives a chat's or
  a background run's place; the three maps go, and what stays in memory
  is only who waits to be woken;
- wakes each waiter when what it waits for is stored (a wake-up carried
  by the transaction that ends a run, fired at its commit), with a look
  every 2 s as a guard;
- lets an agent have up to `[gateway.schedules] runs_at_once` (1 to 8,
  default 3) background runs at once, one for each piece of work; a
  chat makes them all give way;
- makes one gate call, `Kernel::gated` in `core/agents/observe.rs`,
  that every caller's tool call goes through;
- leaves the scheduler one pass, which claims a run's row before it
  spawns the run (so a broken run is recovered alone), and gives tests
  `Passed::settled()` to wait for what a pass started;
- proves the runtime carries several turns at once, and makes its one
  shared step (connecting to the gateway) happen once;
- records the decision as ADR 0111, which amends ADR 0100.

Tests come first at each interface: `Places` with the tests' Postgres,
`gated` with the probe feature, the scheduler through its one pass.

## Technical Context

**Language/Version**: Rust (stable, pinned), in the gateway's core, `sesh-core` and the CLI; `#![forbid(unsafe_code)]` as everywhere in the trusted plane. JavaScript in the untrusted agent runtime (`runtime/`, Node 26 for its tests), as ADR 0027 has it.

**Primary Dependencies**: none new. `tokio` (`sync::watch`, `sync::Notify`, `sync::broadcast`, `task::JoinHandle`), `futures-util`, `axum`, `tokio-postgres` as today. No change to an image, a Compose file or a network.

**Storage**: none new. No table, no column, no index. `runs` is read and written by the statements that exist, moved into `slot.rs`; one new read (an agent's runs in progress, counted by kind and by piece of work). Nothing is stored for "a chat is waiting": it is in memory by design (research R3).

**Testing**: `cargo test -p sesh-gateway --lib runs::slot` for the places; `--lib agents` for the gate and the calls that name a run; `--lib runs`, `--lib relay`, `--lib channel`, `--lib sessions`, `--lib commands` for what is rewired; `--lib features::schedule`, `--lib features::job` for the features whose tests drove `tick`; `cargo test -p sesh-core` for the setting; `cargo test -p sesh-cli --test principles` for the structure checks; `node --test` in `runtime/` for the runtime; `make check` for everything. The stack groups run in CI; `household_work_stack` gains one step.

**Target Platform**: the gateway in its container; each agent's runtime in workerd in its own.

**Project Type**: a restructuring inside one service's core, with one new setting and one behaviour a person can see (several background runs at once).

**Performance Goals**: a chat starts when the last background run of its agent has ended, with no timer between; a wait reads the database at most once every 2 s where it read it 2 to 10 times a second; an agent's three runs are in progress together after one pass.

**Constraints**: the gate's rules, the meaning of made way, limit and waiting, what a run posts and what a runtime is sent do not change. The job and schedule features' code does not change. Changes keep to the files named under Project Structure, because the crate move is built beside this and moves them all.

**Scale/Scope**: new `core/runs/slot.rs`; `core/runs/mod.rs`, `scheduler.rs`, `ending.rs`; `core/relay/mod.rs`; `core/agents/observe.rs`, `mcp.rs`, `call.rs`; `core/channel.rs`; `core/sessions.rs`; `core/data.rs` (one method); `core/kernel/mod.rs` (a field out, a field in, a setting); `core/commands.rs` (two test routes); `core/deferred.rs` (the loop's one line); tests in `core/runs/tests.rs`, `core/relay/tests.rs`, `core/agents/tests.rs`, `features/schedule/tests.rs`, `features/job/tests.rs` and the two single callers of `tick`; `sesh-core` (one setting); `sesh-cli` (`eval/mod.rs`, `tests/principles.rs`, `tests/stack/household.rs`); `sesh-stub-llm` only if the stack step needs a new scripted request; `runtime/src/agent.js`, `runtime/src/tools.js`, `runtime/test/`; `AGENTS.md`, the architecture document, ADR 0111 and the decisions' index.

## Constitution Check

*GATE: passed before Phase 0; re-checked after Phase 1 (unchanged).*

- **I. The control plane is the only trusted zone**: everything moved stays in the gateway's core. The runtime gains nothing it is trusted for: which run a call belongs to is still checked by the gateway (`running_run`), and a call that names no run is now refused where it would be guessed. PASS.
- **II. One way out**: no tool, route or listener is added. An agent's several runs all reach resources through the same gate and kernel. PASS.
- **III. Agents never see secrets**: untouched. PASS.
- **IV. Per-user isolation**: a place is claimed for an agent in a transaction bound to its owner, the owner taken from the agents file, never from an argument; the count of runs is by agent, and an agent is one person's. Several runs of one agent are all for that agent's owner. The wake-ups carry no data. The negative tests stay: another owner's run is not counted, and another agent's chat does not make a run give way. PASS.
- **V. Side effects need approval**: untouched: every change of every run still asks or follows the person's rule; a list still becomes one ask before its run's end. More runs at once means more asks may wait together; the limits on pending asks (`pending_max`, `per_hour`) are an owner's and stay. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: untouched; the gate's lines stay the gateway's fixed words. PASS.
- **VII. Local-first**: untouched. PASS.
- **VIII. Adopt before build**: nothing adopted; no new module reaches an adopted component. The runtime is reached by the seam alone, as before. PASS.
- **IX. Swappable inference**: untouched; the runs share whatever serves `agent-main`. PASS.
- **X. Every guarantee is executable**: strengthened. New structure checks fail on a second place that takes the agent's lock or starts a run's row, on a gate call outside `observe.rs`, and on a second scheduler pass. The production pass, its recovery of a broken run and the start-up recovery get tests they lacked. No check is weakened: each test that called `tick` keeps its assertions and drives `pass`; the tests that asserted "one background run an agent" assert it with the limit at 1 and assert the new behaviour at 3. PASS.
- **XI. sesh knows what it did**: untouched: the record of outside changes is the kernel's and is by call, not by run count. A run recovered alone leaves its siblings' records alone. PASS.
- **Development Workflow**: specify, clarify, plan, tasks, analyze, checklist, then implement, test first.

**An ADR is needed** (AGENTS.md step 3): a rule of the core's changes
(one background run an agent, ADR 0100 d2), and where an agent's place
is decided becomes one of the core's "one place" rules. **ADR 0111, "An
agent's place in a run is decided in one place, and an agent has
several background runs at once"**, in `docs/decisions/`, amends ADR
0100; it is written in its task (tasks.md), not here. No amendment to
the constitution: no principle changes and no check is weakened.

## Decisions

### D1. `core/runs/slot.rs`: `Places` (FR-001, FR-002)

The kernel holds one `Places`. It is the only code that calls the
agent's lock and reads which of an agent's runs are in progress, and
the only code that inserts a chat's or a source's run or moves a queued
run to running. `lock_agent`, `busy` and `busy_background` become
private to it. See [contracts/slot.md](contracts/slot.md), research R1.

### D2. A chat's claim (FR-003, FR-006)

`Places::chat(kernel, agent, chat, wait)` returns the chat's `Started`
or a `Refused`. It marks a chat as waiting (D3), then loops: arm the
agent's wake-up; in one transaction take the lock and, with no run in
progress, insert the chat's run; otherwise wait for the wake-up or
`LOOK_AGAIN`. With `wait` none it answers `409` at the first busy read
and asks nobody to make way. With a wait, the clock runs only while
background runs are what is in the way, and its end is today's `409`
with `runs::BUSY`. `Kernel::start_chat(agent, chat)` stays, as the
claim with no wait (what the test stack's route and the tests call),
refused only by a background run in progress, as before: the test
kit's world keeps several chat runs of an agent in progress;
`Kernel::chat(agent, chat, wait)` is the relay's. The relay's `locks`
and `turn_lock` go: the chat's run in progress is what keeps the next
chat out, from its start until `Turn::end`, which is as long as the
mutex was held. Research R2.

### D3. Giving way is a state (FR-004, FR-005)

For each agent `Places` keeps a `watch` of how many chats wait. A
waiting chat's guard raises it and lowers it on drop. The scheduler's
`go` races the turn against `Places::gives_way(agent)`, and a
background claim is refused while it is above zero. `Kernel.way`,
`way_for` and `make_way` go. Research R3.

### D4. Wake-ups at commit (FR-020, FR-021)

`Rows::wake(Arc<Notify>)` keeps a wake-up with the transaction;
`Tx::commit` fires them once the commit succeeded. `ending::end`,
`cancel_of` and `cut_off` take the kernel's `Places` beside its `Reads`
and register the ended run's agent's wake-up, and the chats' wake-up
when the run was a chat's. `Places::chats_quiet` replaces the 100 ms
loop in `channel.rs`: arm, read, wait for the chats' wake-up or
`LOOK_AGAIN`. Research R4, R5.

### D5. Cards and asks delivered (FR-022, FR-023)

The relay's stream and `mcp.rs`'s `watching` keep `Kernel.delivered`
but arm it before they read and re-arm it each time it fires; their
timer becomes `LOOK_AGAIN`. Research R5.

### D6. A background run's claim, and the limit (FR-007 to FR-011)

`Places::start(rows, new)` and `Places::start_queued(rows, run, now)`
inside the scheduler's transaction: lock; no chat waiting; no chat in progress; fewer
background runs in progress than `Settings::runs_at_once`; none for the
same `(feature, source)`. `[gateway.schedules] runs_at_once` (1 to 8,
default 3) in `sesh-core`, validated with the section, carried by
`main.rs` to the kernel's settings. The scheduler's `due_now` keeps a
count for each agent within a pass in place of its set, and reads the
places through `Places` in place of `busy`; the claim itself decides.
Research R6.

### D7. A call names its run (FR-012)

`Kernel::run_in_progress` becomes `runs_in_progress` (all of them,
newest first). `mcp.rs`'s `run_for`: a named run as today; none named
and one in progress, that one; none named and several, refused with
`SEVERAL_RUNS`, fixed words, nothing run; none in progress, `NO_RUN` as
today. `list_tools` lists for a chat when one is in progress or none
is, else for a background run. Research R6.

### D8. The runtime (FR-013)

`runtime/src/tools.js` gains `once(make)`: a function whose concurrent
callers share one in-flight promise, cleared when it settles.
`agent.js`'s `tools()` connects through it, and so does the reconnect
it hands `gatewayTools`. `runtime/test/turns.test.js` proves the
per-turn parts with turns interleaved; the gateway's tests prove calls
naming different runs at once; a stack step proves two runs of one
agent together in the real runtime. Research R7.

### D9. One gate call (FR-017 to FR-019)

`Kernel::gated(agent, run, tool, room, written, make)` in `observe.rs`
is the only caller of `reserve` and `settle`; `gate_before`,
`gate_after` and `shut_line` become private. `direct`, `execute`,
`call` and the scheduler's `look` each give it the future that makes
the call and write their own answer from `Gated`. `failed` in `mcp.rs`
goes (a failure is one arm of `Gated::Back`). See
[contracts/gate.md](contracts/gate.md), research R8.

### D10. An agent's session (FR-015)

`Live` keeps which run last used each session of an agent.
`session_wait` gets the calling run from the `Cx`; free, its own, or
held by a run no longer in progress, it takes it; else it waits on the
agent's wake-up within `Settings::session_wait` and then refuses with
`IN_USE`. The person's control still comes first. Research R9.

### D11. One pass (FR-024 to FR-027)

`Scheduler::pass` returns `Passed { started, .. }`; `Passed::settled()`
waits for the started runs and gives `Tick { started, posted }`. The
pass claims each run's row (`claim`), then spawns its `run`; the
watcher of a run that panicked ends that run alone
(`ending::cut_off(kernel, Only::Run(id))`) and tells its source.
`tick`, `Going`, `going`, `take`, `give_back`, `is_going`, `settled`,
`settled_after` go; `settled_runs` (a `broadcast` of run ids) serves
`test_run_end`. Every caller of `tick` becomes
`pass().await.settled().await`. See
[contracts/scheduler.md](contracts/scheduler.md), research R10.

### D12. The eval stays one at a time (FR-016)

`eval::eval_gateway` sets `schedules.runs_at_once = 1`. Research R6.

### D13. Checks of the structure (constitution X)

In `crates/sesh-cli/tests/principles.rs`, each failing on a planted
case as its neighbours do:

- `an_agents_place_in_a_run_is_decided_in_one_place`: `lock_agent(`,
  `busy(`, `busy_background(`, a run's row written `running` and the
  move of a queued run to running appear only in `core/runs/slot.rs`,
  tests aside; `turn_lock`, `way_for` and `make_way` are gone and may
  not come back by name (`going` is the one-pass check's).
- `every_tool_result_passes_one_gate_call`: `reserve(`, `settle(`,
  `gate_before(` and `gate_after(` appear only in
  `core/agents/observe.rs`.
- `the_scheduler_has_one_pass`: `core/runs/scheduler.rs` has one
  function that calls `due_now(`, and `fn tick`, `going`, `give_back`
  and `is_going` are nowhere in it.
- `a_wait_is_woken_and_looks_again_slowly`: the relay, the model
  channel, the agent's MCP surface and `slot.rs` hold no sub-second
  sleep; their timers are `LOOK_AGAIN`, at least two seconds.

### D14. The record (FR-028)

ADR 0111 in its task; its row in `docs/decisions/README.md`, ADR 0100's
row and status line marked "amended by 0111"; `AGENTS.md` (the hard
rule for the agent's place and the gate, the core's map: `core/runs/`
and `core/agents/observe.rs`); the architecture document's line on
runs. The diagram does not change: no component and no arrow moves.

## Project Structure

### Documentation (this feature)

```text
specs/117-runs-group/
├── plan.md              # This file
├── research.md          # Phase 0
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1
├── contracts/
│   ├── slot.md          # Places: a chat's claim, a background claim, the wake-ups
│   ├── gate.md          # Kernel::gated and what each caller keeps
│   ├── scheduler.md     # the one pass, Passed, recovery
│   └── settings.md      # runs_at_once
├── checklists/
│   └── requirements.md
└── tasks.md             # Phase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/
├── runs/
│   ├── slot.rs          # new: Places
│   ├── mod.rs           # start_chat through Places; runs_in_progress; lock and busy leave
│   ├── scheduler.rs     # one pass; claim then run; Passed; going and tick leave
│   ├── ending.rs        # registers the wake-ups; cut_off by run
│   └── tests.rs         # tick -> pass + settled; places and recovery tests
├── relay/mod.rs         # locks and the 250 ms loop leave; the stream armed before it reads
├── agents/
│   ├── observe.rs       # gated; gate_before/gate_after private
│   ├── mcp.rs           # direct, execute through gated; run_for; watching armed
│   └── call.rs          # through gated
├── channel.rs           # chats_quiet through Places
├── sessions.rs          # the run that holds a session
├── data.rs              # Rows::wake, fired at commit
├── kernel/mod.rs        # places in, way out, Settings::runs_at_once
├── commands.rs          # test_run, test_run_end on the one pass
└── deferred.rs          # the loop's pass, its result dropped
crates/sesh-gateway/src/features/{schedule,job}/tests.rs   # tick -> pass + settled
crates/sesh-gateway/src/main.rs                            # the setting to the kernel
crates/sesh-core/src/lib.rs                                # runs_at_once, its bounds
crates/sesh-cli/src/eval/mod.rs                            # the eval's gateway: 1
crates/sesh-cli/tests/principles.rs                        # four structure checks
crates/sesh-cli/tests/stack/household.rs                   # two runs of one agent at once
runtime/src/{agent,tools}.js, runtime/test/turns.test.js   # one connect; turns at once
docs/decisions/0111-*.md, docs/decisions/README.md, docs/decisions/0100-*.md (status line)
AGENTS.md, docs/architecture/solutions-architecture.md
```

**Structure Decision**: the gateway's core as it is, with one new file
beside where a run starts, turns and ends (`core/runs/`). Nothing moves
between crates here; the crate move does that, and whichever of the two
is merged second takes the other's paths.

## Overlaps

- **The crate move** (another thread, specs/116 expected): moves
  `crates/sesh-gateway/src/core` to a crate of its own and each feature
  to `crates/features/<name>`. Every file above moves under it. This
  plan adds one file and edits the rest in place; the paths in
  `principles.rs`'s new checks follow whichever layout main has when
  this is merged.
- **PR 275** (the file corpus, specs/115): `household_stack`'s file
  test and the stub's search model; no file in common but the stack
  tests' support, which this does not edit.
- **The folder store** (`feature/folder-store`), **PR 226**, **PR 266**:
  not touched.

## Complexity Tracking

No violation of the constitution to justify.
