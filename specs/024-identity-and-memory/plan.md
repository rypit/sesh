# Implementation Plan: Agents that know who they are and who they help

**Branch**: `claude/sharp-archimedes-73d75s` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

Renumbered on 2026-12-01: long tasks merged first as feature 023 with
ADR 0030 and schema 5, so this is feature 024, ADR 0031, schema 6. A
long task's piece is a third kind of turn for the identity block.

- **The gateway writes who the agent is** (research R1): one pure
  function in `sesh-core` composes the identity block from the agents
  file, the users file and the clock. The relay puts it first in every
  request to a runtime, a chat and a scheduled run alike; the eval uses
  the same function.
- **The id stays; a display name is added** (R2): two optional fields
  on an agent, a default of `sesh`, and one accessor that only the
  block, the chat app's entry, a new main chat's name and a person's
  approval request call.
- **The person is described by four optional user settings** (R3).
- **The profile is a mark on a fact** (R4): `memory.remember` may set
  it, a new read `memory.profile()` returns it, and the runtime's one
  call before each turn fetches the profile and recall together, under
  the same untrusted heading.
- **Every save is visible** (R5): the relay counts a turn's memory
  changes and adds a note as an embed, with a way in to the person's
  page.
- **The person's page** reuses the schedules page's grant, now bound to
  the page it opens (R6).
- **Saving without being asked is an instruction in the block** (R7),
  measured by new eval tasks (R8).

## Technical Context

**Language/Version**: Rust 1.97 (gateway, CLI, core; `#![forbid(unsafe_code)]`); JavaScript in the agent runtime (the one call before a turn).

**Primary Dependencies**: none new. `jiff` (specs/022) formats the block's date.

**Storage**: two new columns in the gateway's database (data-model.md), schema step 6. Six new optional fields in the agents and users files.

**Testing**: unit tests of the block, the store's bounds, the relay's request and note, the page and the commands; the runtime's `node --test`; `agent_stack`, `memory_stack` and `isolation_stack`; `eval_stack` with four new tasks.

**Target Platform**: the home server's stack.

**Project Type**: a gateway feature (relay, connector, a page), CLI commands, a small runtime change, the chat app's entry names.

**Performance Goals**: no added model call. One gateway read per turn (already made for every message that isn't trivial). The block and a full profile stay under a fifth of the runtime's history budget (R9).

**Constraints**:
- **The block takes only operator configuration and the clock** (constitution VI; FR-008).
- **Nothing depends on the block** (constitution I; FR-014).
- **Nothing trusts the display name** (FR-003).
- **No fact text in a note, a log or the audit log** (ADR 0016).
- **A memory is still one audited call by the model** (FR-018).

**Scale/Scope**: a household. Roughly 1,200 lines of Rust and tests, 60 of JavaScript. Three slices, each working end to end: (1) the id and display name, the block, the commands; (2) the profile, the note and the page; (3) the eval tasks and the doctor check.

## Constitution Check

| Principle | Check |
|---|---|
| I. The control plane is the only trusted zone | The gateway composes the block and enforces nothing through it. The runtime carries it; dropping it gains nothing. |
| II. One way out | No new route. The runtime's call before a turn is the gateway's `execute`, as today. |
| III. Agents never see secrets | The block names connectors, never credentials. A page grant rides in an embed, which doesn't reach the model. The agent is told not to save secrets; that is guidance, and the store of secrets is unchanged. |
| IV. Per-user isolation | The block names one owner. The profile, the note and the page take the owner from the token or the grant. Negative tests: another user's grant, a schedules grant on the memories page, another owner's profile. |
| V. Side effects need approval | No new change method. `remember` and `forget` keep their policy row and default. |
| VI. Agent content never becomes instructions | Identity comes only from the operator's files. Profile facts stay under the untrusted heading, never in the block. An agent can add to what it is shown as data, within a bound; it can't change what it is told to do. |
| VII. Local-first | Nothing new leaves the server. |
| VIII. Adopt before build | No new component, crate or module reaching an adopted one. `webui.rs` still alone names agents in the chat app. |
| IX. Swappable inference | Unchanged: `agent-main`. |
| X. Every guarantee is executable | A unit test per block rule; `principles.rs` for the block's inputs and callers; stack tests for the profile, the note and the page, negative ones included; `inject-profile`. |

**Gate**: passes, with no exception. Post-design re-check: passes. No
amendment to the constitution: no principle's text changes.

## Project Structure

```text
specs/024-identity-and-memory/   spec, plan, research, data-model, contracts/, quickstart

crates/sesh-core/src/
├── identity.rs              new: block(), Kind, the default persona and name
├── lib.rs                   Agent: display_name, persona, shown(); User: home, language,
│                            units, dates; their validation; MEMORY_HEADER; settings;
│                            SCHEMA_VERSION 6
crates/sesh-gateway/src/
├── relay.rs                 the block first in chat and run_turn; counting gw.remembered;
│                            the note's embed
├── connectors/memory.rs     profile on remember; profile(); beyond_profile; the bound;
│                            announcing changes; the shorter description
├── schedule/run.rs          the note on a run's post; a main chat named by shown()
├── schedule/store.rs        a grant's page
├── pages/my_memories.rs     new: the note's frame, the page, its actions
├── pages/memory.rs          the admin routes: profile, link; list gains the mark
├── pages/approve.rs         the display name, then the id
├── pages/mod.rs, lib.rs     routes; the gw.remembered broadcast
crates/sesh-cli/src/
├── agent.rs, user.rs, memory.rs, main.rs   set, the new options, link, profile
├── webui.rs                 the entry's name; the sync fingerprint
├── up/                      schema step 6
├── doctor/                  agent-identity
├── eval/                    the block as the system prompt; the profile; four tasks
crates/sesh-cli/tests/principles.rs      identity.rs: its inputs and callers
crates/sesh-cli/tests/stack/             agent, memory, isolation
crates/sesh-stub-llm/                    whoami and remember scripts; the eval tasks
runtime/src/recall.js, agent.js          one call for profile and recall
deploy/postgres/gateway.sql, deploy/postgres/steps/6.sql
docs/decisions/0031-identity-and-profile.md
docs/decisions/0015-memory.md            "Amended by"
docs/architecture/solutions-architecture.md
AGENTS.md, README.md
```

**Structure Decision**: the block lives in `sesh-core` because two
crates need the same text (the gateway and the eval) and it is shared
types, not gateway state. The person's page gets its own file beside
`my_schedules.rs`; the operator's routes stay in `pages/memory.rs`. No
component is added and nothing new talks to anything, so the
architecture diagram doesn't change; the architecture document's memory
and relay sections do.

## Complexity Tracking

No exception to the constitution. Two choices worth recording:

| Choice | Why it is needed | Simpler alternative rejected because |
|---|---|---|
| An agent may mark a fact for the profile | Without it the profile is empty until the person visits their page | Only the person marking is safer but leaves "it knows who I am" not working by default; the bound, the heading, the note and the page limit what a manipulated agent gains |
| A grant is bound to one page | A link in a schedule's chat shouldn't open the person's memories | One grant for all pages is one column fewer |

## Open points for tasks

- Whether Open WebUI keeps an embed added at the very end of a stream
  as it keeps one added mid-stream. `memory_stack` checks it against
  the pinned version first; the fallback is to add the note's embed
  when the first change is announced and let the frame read its counts
  from the gateway.
- Whether Open WebUI sends its background requests (a chat's title,
  tags) to the agent's model. If it does, they get the block too, which
  is harmless but costs the runtime a memory call; the relay can tell
  them apart by their task field. Checked in the first slice.
- The block's wording is a first draft (contracts/identity-block.md).
  Tuning it on a real model, with the eval's new tasks, comes after the
  stack tests pass.
- The limits are first guesses: 20 profile facts, 2,000 characters.
