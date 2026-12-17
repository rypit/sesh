# Implementation Plan: Checked ReAct and one model

**Branch**: `claude/project-thread-rsnsx2` | **Date**: 2026-12-17 |
**Spec**: [spec.md](spec.md) | **Decision**: ADR 0088

## Summary

Keep ReAct as the loop. Put a gate the gateway owns between every tool
result and the model's next thought, and carry a goal's plan across runs
in a ledger the gateway keeps, so a goal is a chain of short steps, each
proven from the record. Size every request once, from a draft plan that
code scores, into quick, working or goal; a schedule is a when that
holds a sized request. Save proven goals as playbooks on the person's
yes. Build it test-first, after an eval baseline, in about 17 PRs.

## Technical context

- **Language**: Rust for everything in the gateway (the gate, sizing,
  plans, playbooks); JavaScript only for the runtime's turn words and
  the observation note's field (`runtime/src/agent.js`).
- **Storage**: Postgres, the gateway's database, new owner tables under
  forced row-level security (data-model.md).
- **Model**: the sizing call and the optional later judge use the
  gateway's model channel (`core/channel.rs`) under core purposes. The
  agent's own turns are unchanged: LiteLLM to the operator's inference
  server.
- **Testing**: kernel and feature tests for each part; the conformance
  walk unchanged; new eval tasks in `crates/sesh-cli/src/eval/suite.rs`
  with fakes in `crates/sesh-stub-llm/src/fakes/`; stack groups as
  today.
- **Constraints**: a quick request's added wait under one second on the
  reference Mac (SC-006); one background run per agent stays.

## Constitution check

| Principle | Complies | How |
| --- | --- | --- |
| I. Control plane is the only trusted zone | Yes | The gate, scoring, evidence checks and taint are gateway code. The plan, facts, notes and playbooks are agent text, stored and shown as untrusted. |
| II. One way out | Yes | No new tool reaches anything but the gateway; new actions are `goal` and core actions through the kernel. |
| III. Agents never see secrets | Yes | Nothing here reads or returns a secret. The gate's envelope is fixed words. |
| IV. Per-user isolation | Yes | Every new table is owner-scoped; the conformance walk covers new actions; playbooks are never shared (ADR 0022). |
| V. Side effects need approval | Yes, tightened | Every change still passes the kernel's gate. Approvals on the start card are standing rules the person makes on the gateway's card, bound to one goal or schedule. Taint stops rules for a run. |
| VI. Agent-authored content never trusted implicitly | Yes | A playbook is saved only on the person's press and holds structure checked by code; its words stay untrusted; it widens nothing. It never enters this repository. |
| VII. Local-first | Yes | The sizing call is on the local model channel. |
| VIII. Adopt before build | Yes | No new component. Draws on the existing index, `core/links`, the channel and the eval. |
| IX. Swappable inference | Yes | The sizing call uses an alias; the note's form uses the OpenAI-compatible API's structured output where the server offers it, and a parsed fallback where not. |
| X. Every guarantee is executable | Yes | Each part lands with its tests first (tasks.md); new negative tests: another owner's plan, playbook and facts are refused; a tainted run's change asks under a bound rule; a step can't be ticked with another goal's entries. |

## Project structure

```text
specs/092-checked-react-one-model/
├── spec.md
├── plan.md
├── research.md
├── data-model.md
└── tasks.md
docs/decisions/0088-checked-react-and-one-model.md
```

Code, when built (not in this change):

```text
crates/sesh-gateway/src/core/
├── agents/gate.rs        # the observation gate (FR-010 to FR-018)
├── plans.rs              # sizing, plans, steps, facts (from #221's branch)
├── plans/score.rs        # the score and tiers in code
├── playbooks.rs          # playbooks (FR-060 to FR-065)
├── cards/plan.rs         # the start card (from #221's branch)
└── policy.rs             # rules bound by run_source (from #221's branch)
crates/sesh-gateway/src/features/goal/     # ledger use, checkpoint, done, stall
crates/sesh-gateway/src/features/schedule/ # when + sized request
crates/sesh-cli/src/eval/suite.rs          # goal tasks
crates/sesh-stub-llm/src/fakes/            # failing, empty, repeating fakes
runtime/src/agent.js                       # the note's field, the recital
```

## Phases

The order follows the research (research.md R7): measure, then gate,
then ledger, then the rest. The baseline may reorder phases 1 and 2.

- **Phase 0, measure** (no change to how goals run): eval goal tasks;
  baseline on main; this spec and ADR 0088 updated with the baseline.
- **Phase 1, the gate**: envelope for failed, waiting and empty results;
  repeats and early stop; cut and shape; outside text and taint.
- **Phase 2, the ledger**: schedules start work; plan and facts recited;
  structured checkpoint and evidence ticks; done check; stall, replan
  and stuck card.
- **Phase 3, extend**: the note as a typed field; plan at intake with
  approvals on the start card; optional done judge; size and route;
  playbooks.

## Complexity tracking

| Addition | Why it is needed | Simpler way rejected because |
| --- | --- | --- |
| A sizing call per chat request | Routing by complexity, which the agent misjudges alone | Trigger words were rejected by the person; the agent's own judgement is what fails today |
| Plans in the core, not in `goal` | The gate, the kernel's bound rules and schedules all read them | In `goal`, a schedule would have to name another feature |
| Playbooks | Reuse of proven work (R5) | Memory facts hold 500 characters of words, not checked steps |
