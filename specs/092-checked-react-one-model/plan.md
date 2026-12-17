# Implementation Plan: Jobs

**Branch**: `claude/project-thread-rsnsx2` | **Date**: 2026-12-17 |
**Spec**: [spec.md](spec.md) | **Decision**: ADR 0088

## Summary

Keep ReAct as the loop, and give it one unit of work: the job. Every
chat message and every schedule firing makes a job in the core, with a
plan whose size (quick, working, long) code reads from its shape. A
gate the gateway owns sits between every tool result and the model's
next thought. A long job runs one step per run from a ledger the
gateway keeps, each step proven from the record, and starts only on the
person's yes on one start card that also holds its approvals. A
schedule is a when and a template; a proven long job can be saved as a
playbook. The `goal` feature is removed. Build it test-first, after an
eval baseline, in about 16 PRs.

## Technical context

- **Language**: Rust for everything in the gateway (jobs, planning, the
  gate, templates); JavaScript only for the runtime's turn words and
  the note's field (`runtime/src/agent.js`).
- **Storage**: Postgres, the gateway's database, new owner tables under
  forced row-level security (data-model.md).
- **Model**: the planning call and the optional later judge use the
  gateway's model channel (`core/channel.rs`) under core purposes. The
  agent's own turns are unchanged: LiteLLM to the operator's inference
  server.
- **Testing**: kernel and feature tests for each part; the conformance
  walk unchanged; new eval tasks in `crates/sesh-cli/src/eval/suite.rs`
  with fakes in `crates/sesh-stub-llm/src/fakes/`; stack groups as
  today.
- **Constraints**: a quick job's added wait under one second on the
  reference Mac (SC-006); one background run per agent stays.

## Constitution check

| Principle | Complies | How |
| --- | --- | --- |
| I. Control plane is the only trusted zone | Yes | Jobs, sizing, the gate, evidence checks and taint are gateway code. Plans, facts, notes and templates are agent text, stored and shown as untrusted. |
| II. One way out | Yes | The new tools, `job_report` and `job_replan`, are core tools through the kernel; nothing reaches anything but the gateway. |
| III. Agents never see secrets | Yes | Nothing here reads or returns a secret. The gate's envelope is fixed words. |
| IV. Per-user isolation | Yes | Every new table is owner-scoped; the conformance walk covers the new tools; templates are never shared (ADR 0022). |
| V. Side effects need approval | Yes, tightened | Every change still passes the kernel's gate. Approvals on the start card are standing rules the person makes on the gateway's card, bound to one job or schedule. Taint stops rules for a run. An agent can no longer start a long job; only the person can. |
| VI. Agent-authored content never trusted implicitly | Yes | A playbook is saved only on the person's press and holds structure checked by code; its words stay untrusted; it widens nothing. It never enters this repository. |
| VII. Local-first | Yes | The planning call is on the local model channel. |
| VIII. Adopt before build | Yes | No new component. Draws on the existing index, `core/links`, the channel and the eval. |
| IX. Swappable inference | Yes | The planning call uses an alias; the note's form uses the OpenAI-compatible API's structured output where the server offers it, and a parsed fallback where not. |
| X. Every guarantee is executable | Yes | Each part lands with its tests first (tasks.md); new negative tests: another owner's job, steps, facts and templates are refused; a tainted run's change asks under a bound rule; a step can't be ticked with another job's entries; no agent tool starts or resizes a job. |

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
├── jobs/mod.rs           # jobs, states, limits (FR-001 to FR-006)
├── jobs/plan.rs          # the planning call and parser (from #221's branch)
├── jobs/size.rs          # the size, read in code
├── jobs/steps.rs         # job_report, evidence, done check, stalls, replan
├── jobs/templates.rs     # schedule templates and playbooks
├── agents/gate.rs        # the observation gate (FR-030 to FR-038)
├── cards/start.rs        # the start card (from #221's branch)
├── cards/job.rs          # the plan card (FR-048), stuck, done, save
├── cards/model/          # a new closed block, Tracker (render.rs, style.css)
├── runs/                 # a run's source is a job; Goal goes
└── policy.rs             # rules bound by run source (from #221's branch)
crates/sesh-gateway/src/features/schedule/ # a when and a template id
crates/sesh-gateway/src/features/goal/     # removed
crates/sesh-cli/src/eval/suite.rs          # long tasks
crates/sesh-stub-llm/src/fakes/            # failing, empty, repeating fakes
runtime/src/agent.js                       # the note's field, the recital
```

## Phases

The order follows the research (research.md R7): measure, then the
gate, then jobs, then the rest. The baseline may reorder phases 1 and 2.

- **Phase 0, clear the ground and measure**: the `goal` feature and the
  dead code only it read are removed first (the person's call: nothing
  is built beside the old model); then eval long tasks; a baseline on
  main with plain runs; this spec and ADR 0088 updated with the
  baseline.
- **Phase 1, the gate**: envelope for failed, waiting and empty
  results; repeats and early stop; cut and shape; outside text and
  taint. It works per run, so it lands before jobs exist.
- **Phase 2, jobs**: every chat turn is a quick job (no change the
  person sees); planning and size; the start card with approvals; long
  jobs with steps, evidence and the done check; stalls, replan and the stuck card; the backstop; the plan
  card's tracker.
- **Phase 3, extend**: schedules as a when and a template; the note as a
  typed field; playbooks; optional done judge.

## Complexity tracking

| Addition | Why it is needed | Simpler way rejected because |
| --- | --- | --- |
| A planning call per chat message | Sizing by complexity, which the agent misjudges alone | Trigger words were rejected by the person; the agent's own judgement is what fails today |
| Jobs in the core, not a feature | Chat turns, schedules, the gate and the kernel's bound rules all read them | Keeping `goal` beside chat turns is two kinds of work with a handover between them, which the person rejected |
| Templates | A schedule's approved plan and reuse of proven work (R5) | Memory facts hold 500 characters of words, not checked steps |
