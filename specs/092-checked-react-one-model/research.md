# Research: Checked ReAct and one model

Sources read on 2026-12-17. sesh's code read at commit 5ecf621.

## R1. Keep ReAct; gate the observation

- **ReAct** (Yao et al., arXiv 2210.03629): on HotpotQA, ReAct
  hallucinated in 0% of sampled failures against 56% for chain of
  thought; its failures were reasoning errors including loops (47%) and
  uninformative search results (23%). *Decision*: keep the loop; gate
  bad observations and repeats.
- **Focused ReAct** (arXiv 2410.10779): restating the question each step
  and stopping on a repeated action raised Llama 3.1 8B from 14% to 23%
  and Gemma 2 2B from 2% to 13%. *Decision*: recite the step; stop on
  repeats (FR-035, FR-022).
- **Anthropic, handle tool calls and implement tool use**: send failures
  as results with `is_error`; write errors that say what went wrong and
  what to try next; return only high-signal fields with stable ids.
  *Decision*: FR-031, FR-037.
- **CRITIC** (arXiv 2305.11738): self-correction without outside feedback
  barely helps; checking with tools does. *Decision*: a step is proven by
  the record, never by the model grading itself (FR-041).

## R2. Carry a plan across runs

- **Anthropic, effective harnesses for long-running agents**: agents
  declared victory early; fixes were a feature list the agent may only
  flip to passing, a progress file, one feature per session.
  *Decision*: a plan the agent can only tick with evidence, one step per
  run (FR-023, FR-041).
- **Magentic-One** (arXiv 2411.04468): a task ledger and a progress
  ledger; a stall counter over 2 triggers a replan; removing the ledgers
  cut GAIA results by 31%. *Decision*: FR-043, FR-044.
- **Plan-and-Act** (arXiv 2503.09572): replanning after steps beat a
  static plan by 10 points on WebArena-Lite. *Decision*: replan from
  observations, not only at the start.
- **Manus, context engineering**: recite the todo list so goals sit at
  the end of the context; keep failures in view; keep the tool list
  stable. *Decision*: FR-022; the gate never hides a failure.
- **Ord, agent half-life** (arXiv 2505.05115): success falls as if each
  minute carries a fixed risk; doubling a task's length roughly squares
  success. *Decision*: cut long jobs into short checked steps.

## R3. Size by complexity, not words

- **Anthropic, building effective agents**: find the simplest solution
  and add complexity only when needed; routing sends each input to the
  path that fits it.
- **Anthropic, multi-agent research system**: agents struggle to judge
  appropriate effort; simple fact-finding needs one agent and 3 to 10
  calls; early versions spawned 50 subagents for simple queries.
- **Adaptive-RAG** (arXiv 2403.14403): a small classifier sizes each
  query and picks the simplest strategy that fits; its labels come from
  which strategy actually succeeded. *Decision*: tier limits come from
  the eval's smallest-size labels (FR-012, FR-090).

## R4. Injection safety

- **Design patterns for securing LLM agents against prompt injection**
  (Willison's summary, 2025): once an agent has ingested untrusted input,
  it must be constrained. *Decision*: taint suspends rules for the run
  (FR-038).
- **CaMeL** (arXiv 2503.18813): separating control flow from untrusted
  data solved 77% of AgentDojo tasks with provable security, against 84%
  undefended. *Decision*: out of scope now; a later option for agents
  with scripts.

## R5. Reuse what worked

- **Agent Workflow Memory** (arXiv 2409.07429): saving routines from
  successful runs and handing the matching ones back raised success by
  24.6% (relative) on Mind2Web and 51.1% on WebArena, with fewer steps.
- **Voyager** (arXiv 2305.16291): a growing library of executable
  skills, refined with feedback and self-checks, reused for new tasks.
  *Decision*: playbooks, saved only from long jobs whose every step was
  proven and only on the person's yes (FR-070 to FR-074). Unlike
  Voyager's code, a playbook holds structure, not code, and runs through
  the kernel like any plan.

## R6. Options weighed

| Option | Catches | Cost | Security fit | Fit for a 3B-active model |
| --- | --- | --- | --- | --- |
| A. Better words only | Little | Smallest | Neutral | Poor |
| B. Gateway gate | Failed, empty, cut, repeated results; loops | Small, Rust only, no model call | Strong | Good |
| **C. B + ledger and note (chosen)** | B, plus drift, early "done", forgotten steps, stuck jobs | Medium | Strong: the ledger is untrusted data, citations checked | Good |
| D. C + model-judged gate | Off-topic results; claims code can't test | A model call per result or step | Adds an injection surface | Mixed: the judge is the same small model |
| E. Plan-then-execute in code | Injection changing the plan | Large | Strongest | Weak: brittle plans |

## R7. How the plan is evaluated

The person asked to evaluate before building. Two evaluations:

1. **The design**, by review of this spec and ADR 0088: does the one
   model hold for every way work starts today; does any part widen what
   an agent can do; is anything here unneeded for the eval's failures.
2. **The effect**, by the eval (FR-090 to FR-092): the long tasks are
   built first and a baseline taken on main, on the stub and on the
   reference Mac. Each later part must move its success criterion on
   the same tasks, or it is dropped. The order of phases 1 and 2 may
   change once the baseline shows which failures are most common.

## R8. Patch the goal feature, or rebuild around jobs

The first draft of this spec kept `goal` and added sizing, a ledger and
the gate around it. In review the person found that the goal model
shaped the design more than the problem did: a chat turn and a goal
were two kinds of work, sizing was a handover between them, and the
agent could still start a goal on its own (ADR 0030).

Built from the start, the same research gives one unit: a job, with a
plan whose length decides how it runs. Every source above treats a
short task and a long one as the same loop with a different plan (the
harness's feature list, Magentic-One's ledgers, Manus's todo list); none
has a second kind of work for long tasks. sesh is built as if fresh
(ADR 0043 d30) and has no users, so removing `goal` costs no migration.

| | Patch `goal` | Jobs (chosen) |
| --- | --- | --- |
| Kinds of work | Two: chat turn, goal | One: job, sized quick, working or long |
| Who starts long work | The agent, or sizing | Only the person, on the start card |
| Where the plan lives | Core plan tied to a goal row | The job |
| Chat turns get the gate and evidence ticks | Only working turns, by a side path | Every working and long job, the same way |
| Code removed | None | The `goal` feature and ADR 0030 |
| Risk | Low per PR, two models kept | One larger PR (T023) that swaps `goal` for long jobs |
