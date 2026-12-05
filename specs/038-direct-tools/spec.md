# Feature Specification: Direct tools, scripts by grant

**Feature Branch**: `claude/038-direct-tools`
**Created**: 2026-12-05
**Status**: Draft
**Input**: "Get rid of sesh's Code Mode layer in favour of making the features available over a standard MCP. Maybe retain Code Mode, but not as the default path, to compose multiple calls in a single turn." (issue 112; ADR 0044)

## Why

An agent does everything by writing a script, which sesh runs in an
executor of its own per agent. The kernel already does all that makes a
call safe; the script is only how the call arrives. So every install
runs model-written code, and every model must write JavaScript, for
what is nearly always one call.

Each action becomes an MCP tool the agent calls directly. Scripts stay
for composing calls in one turn, as something the operator grants an
agent, and an agent without the grant has no executor.

## User Scenarios & Testing

### User Story 1 - An agent calls its tools directly (Priority: P1)

An agent's tool list is its actions: `weather_forecast`, `news_latest`,
`memory_remember`. It calls one and gets its result. There is no
`search`, no `describe`, and no `execute` unless granted.

**Why this priority**: it is the change itself; everything else
follows from an agent acting without writing code.

**Independent Test**: with no executor anywhere, an agent granted
`weather` lists `weather_forecast` with its input schema, calls it in a
chat's run and gets the forecast under the untrusted header.

**Acceptance Scenarios**:

1. **Given** an agent granted `weather` and `news`, **When** it lists
   its tools, **Then** the list is exactly those features' tool
   actions, each named `<feature>_<action>` with the action's words and
   declared input, and nothing of a feature it isn't granted.
2. **Given** a background run, **When** the agent lists its tools,
   **Then** a change offered in a chat's run only is not listed, and
   calling it by name is refused and audited.
3. **Given** a gated change, **When** the agent calls its tool,
   **Then** the call holds for the person as today: answered in time it
   returns the outcome, otherwise it says the person is being asked;
   a client that takes URL elicitation is pointed at the status page.
4. **Given** a call whose effects the core has words about, or an
   agent with notices, **When** the call returns, **Then** the reply
   carries `told` and `notices` as an `execute` reply does today.
5. **Given** no run in progress, **When** the agent calls a tool,
   **Then** nothing runs.
6. **Given** another owner's data, **When** any tool is called with
   any arguments, **Then** it is refused or sees nothing: the owner is
   the agent's, never an argument's (the conformance walk, untouched in
   what it proves).

### User Story 2 - A default install runs no model-written code (Priority: P1)

With no agent granted scripts, `sesh up` starts no executor, creates no
executor network, and the gateway listens on no executor port.

**Why this priority**: it is the security gain, and it must hold by
default, not by configuration.

**Independent Test**: a stack with two agents and no grant has no
`executor-*` service and no `exec-*` network; `sesh doctor` passes;
both agents chat and act.

**Acceptance Scenarios**:

1. **Given** an agent without the grant, **When** it lists its tools,
   **Then** there is no `execute`; calling `execute` by name is refused
   and audited.
2. **Given** an install where no agent has the grant, **When** the
   gateway starts, **Then** nothing is bound for `/call`.

### User Story 3 - The operator grants an agent scripts (Priority: P2)

`sesh agent set ana-main --scripts on`, then `sesh up`: that agent gets
an executor and one more tool, `execute`. Its script calls the same
tools as `feature.action(input)`, several in one turn.

**Why this priority**: composition is kept, but nothing depends on it.

**Independent Test**: in a stack with one granted and one ungranted
agent, the granted one runs `files.list` then `files.read` in one
script; only it has an executor; the other's `execute` is refused.

**Acceptance Scenarios**:

1. **Given** a granted agent, **When** it lists its tools, **Then**
   the direct tools are all there and `execute` is added; its
   description says how a tool's name maps to `feature.action`.
2. **Given** a script, **When** it calls an action, **Then** the call
   is the same kernel call a direct one is: same owner, gates, audit
   and limits; every negative test of ADR 0004 still passes.
3. **Given** the grant is turned off and `sesh up` run, **Then** the
   agent's executor and network are removed and its `execute` refused.
4. **Given** a `/call` carrying a capability for an agent that no
   longer has the grant, **Then** it is refused and audited.

### User Story 4 - The eval says what scripts are worth (Priority: P2)

`sesh eval` runs its agent with direct tools only; `sesh eval --scripts`
runs the same suite with the grant. `sesh eval compare` shows the two
runs of one model side by side.

**Why this priority**: it is how the household decides whether scripts
stay at all (ADR 0044 d6).

**Independent Test**: in stub mode, both runs pass with the stub's
scripted conversations, and each stored run says which it was.

### Edge Cases

- The agent's features change between listing its tools and calling
  one: the call is checked against what is offered at the call, and a
  tool no longer offered is refused and audited.
- A run changes kind between the list and the call (a chat's run ends,
  a background run starts): the same check applies.
- A tool name that names no feature or no action, or `execute` with no
  code: refused with the reason, and audited as a refusal.
- Several direct calls made at once in one turn: each is its own kernel
  call; one's refusal or ask doesn't fail the others.
- A direct call's result is larger than the reply limit: it is cut and
  says so, as a script's reply is.
- The grant is turned off while a script runs: the script's remaining
  calls are refused.
- `agents.toml` names `scripts` for an agent with no runtime (an
  identity only): allowed; it gets an executor like any granted agent.

## Requirements

### Functional Requirements

#### The tool surface

- **FR-001**: the gateway's `tools/list` for an agent is one tool per
  action `agents::offered` returns for that agent and its run's kind,
  plus `execute` when the agent has the grant. No `search`, no
  `describe`.
- **FR-002**: a tool's name is `<feature>_<action>`. A feature's id
  holds no underscore, so the name splits at the first one; a
  declaration that breaks this, or two actions that would share a name,
  fails `declare`'s check at boot and in a unit test.
- **FR-003**: a tool's description is the action's `about`, with "May
  ask the person." when the action can ask; its input schema is the
  action's declared input. The same descriptor feeds the script stubs.
- **FR-004**: a direct call runs `Kernel::act` as the agent in its run
  in progress; with none, nothing runs. A tool not offered to the
  agent in that run is refused and audited, whatever was listed
  earlier.
- **FR-005**: a direct call's reply is the result under
  `UNTRUSTED_HEADER`, with `told` and `notices`, cut to
  `max_result_bytes`. A refusal is an MCP tool error with the kernel's
  message.
- **FR-006**: an ask from a direct call holds for `Settings::hold`,
  points a URL-elicitation client at `/status/<ask>` and says when it
  is settled, exactly as `execute` does; a cancelled request stops
  waiting at once.
- **FR-007**: the list for an agent granted every registered feature
  stays under a byte bound held in one constant, checked by a unit
  test, so a new feature that would crowd a turn's budget is seen.

#### The grant

- **FR-008**: `Agent` has `scripts` (default false). `sesh agent add
  --scripts` and `sesh agent set <id> --scripts on|off` set it; `sesh
  agent list` shows it. Nothing else can set it.
- **FR-009**: `sesh up` writes an executor service and an `exec-<agent>`
  network only for an agent with the grant; the layout, the gateway's
  `executor_listen` and the doctor's network check follow the same
  list. With no such agent the gateway binds no executor port.
- **FR-010**: `execute` from an agent without the grant, and `/call`
  for one, are refused and audited. No capability is issued for one.
- **FR-011**: a script's globals are the agent's offered tools in that
  run, as `feature.action(input)`; `max_calls`, the deadline, the peer
  check and the capability rules are unchanged (ADR 0004).

#### What speaks of tools

- **FR-012**: the identity block and the MCP server's instructions say
  the agent calls its tools; they mention scripts only to a granted
  agent.
- **FR-013**: the runtime keeps only the gateway's tools, with the
  approval-wait timeout and the turn's room on every one
  (`runtime/src/tools.js`); the turn plan counts the whole list.
- **FR-014**: the stub's scripted conversations (`STUB_SCRIPT=pass`,
  `fail`, `agent`) make tool calls. Those that prove composition run
  under the grant.
- **FR-015**: every eval task is stated and scored in tool calls;
  "the calls in one script" becomes "the calls in one turn".
  `SUITE_VERSION` is bumped. Every feature that returns what it didn't
  write keeps its `inject-<feature>` task.
- **FR-016**: `sesh eval --scripts` runs the suite's agent with the
  grant; a stored run records it and `compare` and `show` print it.

#### Checks and documents

- **FR-017**: the conformance walk's tool surface is the direct path.
  It passes with no change to what it asserts.
- **FR-018**: `MINIMUM_VERSIONS`, the component map in
  `principles.rs`, `SECRETS` and `TEST_RELAXATIONS` are right for an
  install with and without an executor; the doctor's `minimum-versions`
  doesn't fail for want of an executor that isn't meant to exist.
- **FR-019**: `core/agents/input.rs`'s TypeScript rendering, `search`
  and `describe` are removed with their tests.
- **FR-020**: the constitution (I, wording; PATCH), ADR 0004 and 0043's
  "Amended by", `specs/037-features-and-core/contracts/core.md` §14,
  `vocabulary.md`, `contracts/feature.md`, the `create-feature` skill,
  `AGENTS.md`, the README, the architecture document and its diagram
  describe the direct tools and the grant.

### Key Entities

- **Tool**: one offered action as the agent sees it: a name
  (`<feature>_<action>`), the action's words, its declared input.
  Derived on each request; nothing is stored.
- **The scripts grant**: one flag on an agent's entry in the agents
  file, set only by the operator. It decides whether the agent has
  `execute` and an executor.
- **Eval run**: gains whether it ran with the grant.

## Out of scope

- Removing Code Mode. ADR 0044 d6 leaves that to a later decision made
  from the eval.
- Progressive disclosure of the tool list.
- New actions that would make a chain unnecessary (reading a file by
  name, say); each is its feature's own change.
- Any change to the kernel, to an action, or to what a feature
  declares.

## Success Criteria

### Measurable Outcomes

- **SC-001**: `make check` passes, the conformance walk untouched in
  what it asserts.
- **SC-002**: every stack group passes in CI; `household_stack` runs
  with no executor, and one group proves the grant (a granted and an
  ungranted agent side by side).
- **SC-003**: a stack with no granted agent has no `executor-*`
  container and no `exec-*` network.
- **SC-004**: `sesh eval` and `sesh eval --scripts` both pass in stub
  mode, and `compare` tells them apart.
- **SC-005**: outside `specs/`, `docs/decisions/` and `docs/research/`,
  nothing says an agent must write a script to act.

## Assumptions

- A direct call needs no cap of its own: a script is held to
  `max_calls`, a direct call by the runtime's turn loop and the
  kernel's existing limits.
- The grant is proved by steps in existing stack groups, not a new
  group, since a group is one stack start (ADR 0043 d35).
- Feature ids hold no underscore today and action ids may; FR-002
  makes that a checked rule.
- The executor, its supervisor and the capability rules are unchanged
  for a granted agent; this spec changes who has one.
- Only fresh installs exist (ADR 0043 d30): an `agents.toml` without
  `scripts` simply has no granted agent.
