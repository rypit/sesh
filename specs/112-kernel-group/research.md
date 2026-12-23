# Research: the kernel group

Read on main at 5334c8f; file and line as they were then.

## R1. Where an ask's state is read and written today

- Decision: `asks.rs` owns the sets, `stands(now)`, the two mappings and every move (plan D1).
- Found: the word `pending` 17 times outside tests. "Pending and past its time" is worked out in `kernel/mod.rs` (the gate, 1156; the answer, 2017), `cards/ask.rs` (687, 1019), `agents/status.rs` (142), `runs/handle.rs` (107), `cards/confirm.rs` (117, for a confirmation). `agents/mcp.rs` (243) and the gate's hold (1417) don't look at the time at all, so a late ask the sweep hasn't marked reads as still waiting there. (state, outcome) is turned into words twice: `cards/ask.rs` 692 and `effects.rs` 505. Asks are selected by `state = 'pending'` in `runs/mod.rs` 623 and `runs/handle.rs` 138; `asks::sweep` and `recover` write `list_rows`.
- Found: the gate treats an earlier late ask in two ways by whether the sweep has run: unmarked, it marks it and refuses with "expired; making the call again asks again"; marked, it asks anew at once. Kept (the spec's edge case), now by whether `expire` moved the row.
- Alternatives: a state machine type per state (typestate): rejected, the rows come from the database and the moves are compare-and-sets there; an enum and one function say as much with less. Putting the mapping in the cards: rejected, the notice needs it too and neither should depend on the other.

## R2. The other three states

- Decision: `lists::State`, `confirm::{Status, Repeat, Stands}`; operations left as it is (plan D2).
- Found: `list_rows.state` allows `refused`, which no code writes (a row not run is `failed`); kept in the set because the table has it. `operations` has `Settled` already and no state read outside its module.
- Found: `confirmations.outcome` has no `unknown` and no `waiting`; a confirmed step's unknown outcome is stored `failed`, and one answered "connect first" is stored `done`. Left as found, named in the ADR.

## R3. The three stored-call paths

- Decision: `Kernel::stored` (plan D3).
- Found, by diffing `run_stored` (2167), `run_confirmed` (2306) and `make_row` (`kernel/lists.rs` 397):

| | ask | confirmation | list row |
| --- | --- | --- | --- |
| must be a change | yes | no (only changes are repeated) | yes |
| change's own check | yes, in the run | no | yes, without the run |
| entry in the run | the ask's own | a new one, made after the checks | none |
| refused before it ran | audit row, entry `refused` | audit row only | audit row only |
| unknown outcome | `unknown` | `failed` | failed |
| effects delivered | yes | yes | no |

- One path: all three must be a change; all get the check, in the run when it is still kept; the entry is the caller's choice; a refusal settles whichever entry there is.

## R4. Opening a context

- Decision: `Kernel::with_cx` with a boxed-future closure, `Lost` for its endings, `Within` for a second feature in the same transaction (plan D4).
- Found: 19 `Cx::new` sites (17 in the core outside tests, counting `takes.rs` three times). Nine never read the flag of work added: `known.rs`, `takes.rs` (3), `kernel/lists.rs` `row_now`, `kernel/mod.rs` `allowed`, `check`, `reads_ask`, `install_rotate`, `cards/ask.rs` (2), `cards/mod.rs`, `runs/scheduler.rs` `with_source`. Of those only `with_source` commits; the rest are rolled back, where no wake is owed. `takes.rs` and `refs.rs` build a context inside an open transaction: `refs.rs` passes the flag on, `takes.rs` makes a new one and loses it.
- Why a closure and not a guard: the transaction borrows its connection, so a value holding both can't be returned; the codebase's `in_tx` already has this shape.
- Why owned captures: a closure generic over the context's lifetime can't borrow the caller's locals; `in_tx`'s callers clone what they need, and so do these. `handler` needs its call's `Rec` inside, hence `Rec: Clone` and the copy's result written back.
- Alternative: leave `handler` on its own copy, since it is the most particular: rejected, it is the site every other was copied from.

## R5. Audit outside the action path

- Decision: `Audit::step` and `Audit::note`; a lost row is logged and counted (plan D5).
- Found: 26 `let _ = …audit.write(…)` in 17 files, and `let _ = self.audit(…)` in `runs/scheduler.rs`. Sorted: 7 outcome rows after a checked attempt; 3 changes with one row written after or beside the change, unchecked (a grant gone at its authority, the retention's prune, a takeover); the rest refusals, counts and records of what happened.
- A takeover can't fail and is made in memory: an attempt and an outcome would be two rows saying one thing. Its one row is written first and must be written.
- The retention can't know whether any row is old enough before it asks (the gateway's role can't read the audit log), so its attempt is written each time.
- The log line is `tracing::warn!`, as the core's other operator-facing warnings are (`deferred.rs`, `alerts.rs`); the counter exists so a test can see a loss without reading the log.
- Alternative: route the core's steps through `Kernel::act` as actions of a core feature: the owner chose against it (answer 5).
- Alternative: return the lost outcome row to the caller as an error: rejected (clarified); the step happened, and the attempt row is in the log.

## R6. Does it need an ADR?

- Decision: yes, ADR 0107. The audit rule for the core's own steps changes what the gateway guarantees about its log (ADR 0020 is "a call that changes something is audited before it acts"; the core's own steps were outside it), and a confirmed step gains a check on the approval path (ADR 0045 d9). `AGENTS.md` step 3 asks for one for either.
- The number: 0103 is taken by a closed pull request's branch (specs/107), 0104 and 0105 by the folder store's branch; 0107 is the first no branch has.
- The spec's number: 111 is left to the fix that lets a chat hear its settled asks, being built now; 107 and 109 are on other branches.

## R7. Keeping out of the notices fix's way

- That fix reads `started.notices` in the relay. Here `Kernel::notices` keeps its signature and its words; only its inside changes (`Said` in place of two strings). A merge with it should touch no shared line but imports.
