# Implementation Plan: The kernel group: states, stored calls, contexts and audit each in one place

**Branch**: `claude/kernel-group-lqiybb` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md) | **ADR**: 0107

**Input**: Feature specification from `specs/112-kernel-group/spec.md`

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Four rules of the core each get one place, with a check in `make check`
that keeps them there:

- an ask's, a list row's and a confirmation's states are closed sets
  their modules own, and each module says where its row stands now and
  makes every move;
- the three stored calls (an approved ask, a confirmed step, an
  approved list row) run through `Kernel::stored`;
- a feature's context is opened only by `Kernel::with_cx`, which ends
  the transaction and wakes the deferred worker;
- the audit module gains `Audit::step` (attempt, the step, its outcome)
  and `Audit::note` (a row nothing waits on, its loss logged and
  counted); no write's failure is discarded.

The one behaviour change: a core step that changes something is refused
when its audit row can't be written (ADR 0107). `Cx::record_status`
goes.

## Technical Context

**Language/Version**: Rust (stable, pinned in `rust-toolchain.toml`, `#![forbid(unsafe_code)]`).

**Primary Dependencies**: tokio, tokio-postgres, tracing (all already the gateway's). None added.

**Storage**: Postgres. No table, column or word changes: each state's column already has its `CHECK`.

**Testing**: `cargo test -p sesh-gateway` against the tests' Postgres (`make test-db`): the ask module's lifecycle, the kernel's stored-call and context tests, the audit-down tests, the conformance walk; `crates/sesh-cli/tests/principles.rs` for the three structural checks; `make check`; CI's stack groups.

**Target Platform**: the gateway's container (Linux), on the household Mac; CI on Linux.

**Project Type**: the gateway (web service), its core only. No feature's code changes.

**Performance Goals**: no added transaction or query on a call's path. `Audit::step` writes the same two rows a step writes today.

**Constraints**: the audit log's words and rows stay as they are for a step that succeeds (the eval and the operator's tools read them); a lost row's log line holds no content; built as if fresh (no migration, no alias).

**Scale/Scope**: about 25 files of `crates/sesh-gateway/src/core/`, one test file of `sesh-cli`, one ADR, `AGENTS.md` and the architecture document's text.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I. The control plane is the only trusted zone**: everything here is the core's own; no feature gains a handle. `Cx`'s constructor becomes private to its module, so a feature (or a core module) can no longer build a context for another owner or actor by hand. PASS, strengthened.
- **II. One way out**: untouched. PASS.
- **III. Agents never see secrets**: untouched; `Audit::step`'s rows carry what today's carry. PASS.
- **IV. Per-user isolation**: `Kernel::with_cx` binds the transaction to the owner exactly as each copy did (`Scope::owner`); the conformance walk runs over it untouched. The stored-call path refuses when the agent's owner is no longer the stored call's, for all three callers. PASS.
- **V. Side effects need approval**: the gate's decisions are the same; where an ask stands is now worked out once, so a late answer can't be read as waiting in one place and expired in another. A confirmed step gains the change's own check. PASS, strengthened.
- **VI. Content is data**: a lost row's log line and the audit rows hold ids and fixed words only. PASS.
- **VII to IX**: untouched. PASS.
- **X. Every guarantee is executable**: each rule has its test (the ask lifecycle, the three stored calls, the wake, the audit-down cases) and a structural check in `principles.rs` with a planted violation. No existing check is weakened: the two reads that refuse when the audit log is down keep refusing. PASS.
- **XI. sesh knows what it did**: the operation record is untouched; a core step's attempt row now always comes before its change. PASS, strengthened.

No principle's text changes, so the constitution's version stays 4.1.0.

Re-check after design: the same. `Audit::note` could look like a weakening (a write whose failure doesn't stop the work), but every site it replaces discards the failure today; it adds the log line and the count.

## Decisions

### D1. An ask's states (FR-001 to FR-004)

`core/asks.rs` owns:

- `State` (`Pending`, `Running`, `Done`, `Denied`, `Expired`) and `Ending` (`Done`, `Refused`, `Failed`, `Unknown`, `Waiting`), each with `as_str` and a parse that fails the read (`data::Error`) on any other word. `Ask.state: State`, `Ask.outcome: Option<Ending>`.
- `Stands` (`Waiting`, `Expired`, `Running`, `Denied`, `Ended(Ending)`) and `Ask::stands(now)`: `Pending` past `expires_at` is `Expired`; `Done` with no outcome reads as `Ended(Unknown)`. `Ask::collectable(now)`: done, not delivered, hold not over.
- `Stands::shown()` → `Shown` (`Waiting`, `Approved`, `Done`, `Declined`, `Expired`) for the card, and `Stands::said()` → `Option<Said>` (`Done`, `Unknown`, `Waiting`, `NotDone`, `Denied`, `Expired`) for the notice: the one mapping. `cards/ask.rs` turns `Shown` into its `Settled` one for one; `effects.rs` turns `Said` into its words one for one.
- The moves: `Ask::new(New)` (always `Pending`), `start` (as today), `deny(rows, id, reason, now)` and `expire(rows, id, now)` (today's `close` with a word), `finish(rows, id, Ending, …)`, `deliver`, `sweep`, `recover`. Each is a compare-and-set returning whether it moved.
- The selects by state that live elsewhere today: `waiting_of_run(rows, run)` (the cancel in `runs/mod.rs`) and `waiting_of_source(rows, kind, source, feature)` (`runs/handle.rs`).
- `take_settled` returns each ask's `Stands` in place of two words.

Readers change to `stands(now)`: the gate (`kernel/mod.rs` `gate`, `hold`, the unique-violation path), `answer_path`, `cards/ask.rs` (`ask_card`, `ask_act`), `agents/status.rs`, `agents/mcp.rs` (`ask_state` becomes `ask_waits`), `runs/handle.rs` `waiting`.

What moves with it (US1 scenario 1), each a place where an unmarked late ask read as waiting, or a marked one read differently from an unmarked one:

- `hold`: a late unmarked ask is expired there and then (`expire`, then `deliver`) instead of answered "still waiting".
- `answer_path` and `ask_act`: an ask already marked expired answers 410 "expired" as an unmarked late one does, instead of 409 "already answered".
- the gate keeps its two steps for an earlier late ask: `expire` moved it (it was unmarked) → refused with "expired; making the call again asks again"; it didn't (already marked) → a new ask, as today.

`asks.rs` keeps writing `run_entries.outcome` for its own ask's entry (the runs group's to take, with the run's own states).

### D2. List rows, confirmations, operations (FR-005 to FR-007)

- `core/lists.rs`: `State` (`Listed`, `Made`, `Skipped`, `Failed`, `Refused`, `Unticked`, `Declined`, `Expired`: the table's set), `ListRow.state: State`, `end(rows, id, State, now)`, `close_all(rows, ask, State, now)`, and the two statements `asks::sweep` and `asks::recover` run on `list_rows` today move here as `expire_with_asks` and `fail_cut_off`, which those two call.
- `core/confirm.rs`: `Status` (`Pending`, `Allowed`, `Denied`, `Expired`), `Repeat` (`Done`, `Refused`, `Failed`), `Stands` (`Waiting`, `Expired`, `Allowed`, `Denied`) and `Confirmation::stands(now)`; the compare-and-set of the answer and the outcome's update become `answer(rows, id, allow, keeps_state, now)` and `ended(rows, id, Repeat)`. `confirm_answer` and `cards/confirm.rs` use `stands`.
- `core/operations.rs` already has `Settled` and no reader of a state outside it; `started` is written only by `start`. It gains nothing but its place in the structural check.

### D3. One stored-call path (FR-008 to FR-011)

`core/kernel/stored.rs` (new): `Kernel::stored(Stored) -> Ran`.

- `Stored { owner, agent, run, feature, action, args, call, note, chosen, confirmed, settles }`, `settles`: `Settles::Ask(id)` (the ask's own entry), `Settles::New` (a confirmation's), `Settles::Nothing` (a list's row; the list's entry is settled from the tally).
- It: builds the actor and the audit entry; reads the run (`run_of(…, stored = true)`), for the record and for the check's context; `derive`; refuses if the owner differs; `find`; refuses unless the action is a change; `check_args`; the change's `check`; on a refusal writes one row "`{note}`, not run: `{reason}`" through `Audit::note` and settles the entry `refused`; otherwise `run(…)` with `Some(call)` and `Some(note)`; delivers the outcome's effects to the run when it has an entry.
- `Ran { ending: Ending, result, waits, confirms }`. `Ending::Unknown` for "acted but not recorded" and "ran, reaches outside, commit failed" (today's two `unknown` cases of `run_stored`).
- Callers: `answer_path` (an ask: `Ran` as it is), `confirm_answer` (maps `Done | Waiting` → `Repeat::Done`, `Refused` → `Refused`, `Failed | Unknown` → `Failed`: today's words), `make_list` (a row is made on `Done | Waiting`, failed otherwise: today's count). `run_stored`, `run_confirmed` and `make_row` go.

Behaviour that moves: a confirmed step runs the change's check (clarified), and a confirmed step refused before it ran gets its `refused` entry in the run (FR-009; today only the audit row). Left as found, for a later change: a confirmed step or a list row answered "connect first" counts as done, and a confirmed step whose outcome is unknown is told as "could not be done".

### D4. One way to open a context (FR-012 to FR-015)

`core/cx.rs`:

- `Cx::new` becomes private to the module.
- `Kernel::with_cx(Open, code) -> Result<T, Lost>`: `Open { feature, owner, actor, run: Option<&Run>, agent: Option<&str>, keep: bool, now: Option<i64> }`; `code: for<'a, 'c> FnOnce(&'a mut Cx<'c>) -> BoxFuture<'a, Result<T, Refusal>>`. It takes a connection, begins the owner's transaction, builds the context (`in_run`, `for_agent`), runs the code, commits when `keep` and the code returned `Ok`, rolls back otherwise, and after a commit wakes `deferred_added` if work was added. `Lost`: `Open(data::Error)` (the code never ran), `Code(Refusal)`, `Commit(data::Error)`; `From<Lost> for Refusal`.
- `Cx::within() -> Within` and `Within::cx(feature) -> Cx`: another feature's context in the same transaction, with the same owner, actor, clock and record of work added. `Files` holds a `Within` in place of its six fields; `takes.rs` uses `self.within().cx(f)`.

Every site moves to it: the kernel's `handler`, `check`, `reads_ask`, `allowed`, `install_rotate`; `kernel/lists.rs` `row_now`; `known.rs`; `hooks.rs` `with_hook`; `deferred.rs` `run_item` and `housekeep`; `cards/mod.rs` `feature_card`; `cards/ask.rs` `during_of` and `ask_about`; `runs/scheduler.rs` `with_source`; the conformance walk's `seed`.

`handler` keeps what is its own inside the code it hands over (the handler's call, a confirmation kept in the same transaction, the call's entry written before the commit) and reads `Lost` for its three endings (never opened; refused; ran and not kept, which for a change that reaches outside is the unknown outcome). `Rec` becomes `Clone` so the entry can be written inside.

### D5. Audit in one call (FR-016 to FR-021)

`core/audit.rs`:

- `Audit::step(entry, step, ended) -> Result<Result<T, E>, Unavailable>`: writes `entry` as `attempted`; `Unavailable` if it can't, and `step` (a future) is never polled; awaits it; writes the outcome row `ended(&result)` gives (`Outcome`, and a reason or the entry's own); a failure there is `lost`.
- `Audit::note(&entry)`: writes it; a failure is `lost`.
- `lost`: `tracing::warn!` with the actor's kind, the feature, the action and the outcome, and a counter (`Audit::lost()`), which the tests read.

Sites:

| Site | Today | Becomes |
| --- | --- | --- |
| `commands.rs` rotate, `notify.rs` settings, `grants.rs` back and forget-with-client, `cards/connect.rs`, `cards/login.rs` forget and save | attempt checked, outcome discarded | `step` |
| `grants.rs` a grant gone at its authority | forgotten, then one row, discarded | `step` (gains its attempt row; refused without it) |
| `deferred.rs` retention | pruned, then a row if any went, discarded | `step` (an attempt and an outcome each time it runs) |
| `sessions.rs` take over | one row, discarded, then taken | the row first, handled: not taken without it |
| `sessions.rs` view opened, input counts, handed back, refused hellos; `ports.rs`; `agents/auth.rs`; `agents/call.rs`; `answers.rs`; `relay/mod.rs`; `grants.rs` wrong browser; `channel.rs` model call; `hooks.rs` egress hosts; `cards/mod.rs` card not drawn; `runs/scheduler.rs` run ended; the stored call not run | discarded | `note` |

The kernel's action path (`run`, `finish`, the gate's rows) and `draw_card` already handle a failed write by refusing and are untouched.

### D6. The checks that keep it so (FR-023)

`crates/sesh-cli/tests/principles.rs`, each with a planted violation:

- `a_states_words_live_in_its_module`: outside `core/asks.rs`, `core/lists.rs`, `core/confirm.rs` and `core/operations.rs`, no core file holds one of their state words as a string compared with `==`, `!=` or a `match` arm on `.state`/`.status`, or in SQL against `asks`, `list_rows`, `confirmations` or `operations` (`state = '…'`, `status = '…'`).
- `a_features_context_is_opened_in_one_place`: `Cx::new(` appears only in `core/cx.rs`.
- `no_audit_write_is_discarded`: no statement of the gateway outside `core/audit.rs` starts `let _ =` and holds `audit.write(`, `.audit(` or `audit.step(`.

### D7. The rest

- `Cx::record_status` is deleted (FR-022); `runs::Status` stays (the job's card and status use it through `Status::of`).
- ADR 0107 records D1 to D6 and what was left as found; it amends ADR 0020 (the core's own steps), ADR 0045 d9 (a confirmed step's check) and ADR 0043 (the context's one opener).
- `AGENTS.md`: the map's kernel paragraph names `Kernel::with_cx`, `Kernel::stored` and where a state lives; a hard rule for the audit calls. `docs/architecture/solutions-architecture.md`: the same in its text where it describes the kernel and the audit log; the diagram is unchanged (no component, no edge).

## Project Structure

### Documentation (this feature)

```text
specs/112-kernel-group/
├── plan.md              # This file
├── research.md          # Phase 0
├── data-model.md        # Phase 1
├── quickstart.md        # Phase 1
├── contracts/           # Phase 1: states.md, stored-call.md, context.md, audit.md
├── checklists/
└── tasks.md             # /speckit-tasks
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/
├── asks.rs                 # D1
├── lists.rs, confirm.rs    # D2
├── kernel/mod.rs           # D1 readers, D3 callers, D4, D5
├── kernel/stored.rs        # D3 (new)
├── kernel/lists.rs         # D2, D3, D4
├── cx.rs                   # D4
├── audit.rs                # D5
├── effects.rs, agents/{status,mcp,auth,call}.rs, runs/{mod,handle,scheduler}.rs,
│   cards/{mod,ask,confirm,connect,login}.rs, known.rs, hooks.rs, takes.rs, refs.rs,
│   deferred.rs, grants.rs, notify.rs, commands.rs, sessions.rs, ports.rs,
│   answers.rs, channel.rs, relay/mod.rs   # readers and sites of D1, D4, D5
└── testing/{conformance,probe}.rs          # D4 (seed), a probe hook that adds deferred work
crates/sesh-cli/tests/principles.rs         # D6
docs/decisions/0107-*.md, docs/decisions/README.md
AGENTS.md, docs/architecture/solutions-architecture.md
```

**Structure Decision**: no new module but `kernel/stored.rs`; each rule moves into the module that already names it.

## Complexity Tracking

None: no principle is bent.
