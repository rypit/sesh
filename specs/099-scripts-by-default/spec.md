# Feature Specification: Scripts on by default

**Feature Branch**: `claude/project-thread-iekczv`
**Created**: 2026-12-19
**Status**: Draft
**Input**: The owner, 2026-12-19, after asking how scripts (Code Mode,
`execute`) work in sesh and hearing that they are a per-agent grant,
off by default (ADR 0044 d3): "I think scripts should be on by default".

## Why

An agent with scripts can make several calls in one turn, a later one
using an earlier one's result without it passing through the model.
Today an operator gets that only by knowing to grant it. The owner
wants it to be what an agent has unless the operator says otherwise.
Every call a script makes still runs through the kernel, so what an
agent may do, and what asks first, doesn't change.

## Clarifications

### Session 2026-12-19

The most conservative reasonable choice for each question the owner
didn't answer, with its reason. The pull request lists them as his to
change.

- Q: Do agents already in `agents.toml` get scripts too? → A: Yes. An
  entry without the line has scripts. The owner has said sesh has no
  users and that he isn't concerned with backwards compatibility, and
  one meaning of an absent line is simpler than two (ADR 0043 d30).
- Q: Does `sesh eval` run with scripts by default? → A: Yes, so its
  result describes what a default install does; `--no-scripts` runs it
  without. The comparison ADR 0044 d6 asks for is made the same way.
- Q: Does `sesh setup` ask about scripts? → A: No. It adds the first
  agent as `sesh agent add` does; the operator turns them off with
  `sesh agent set` like any other agent's.
- Q: Does `--scripts` stay on `sesh agent add` as a no-op? → A: No: no
  alias (ADR 0043 d30); `--no-scripts` replaces it.

## User Scenarios & Testing

### User Story 1 - A new agent can send scripts (Priority: P1)

The operator adds an agent without saying anything about scripts. It
is offered `execute` and has an executor after the next `sesh up`, and
`sesh agent add` says so, with how to turn them off.

**Independent Test**: `sesh agent add` without a flag writes an entry
with scripts, `sesh agent list` shows `scripts`, and `sesh up` writes
an executor and its network for it.

**Acceptance Scenarios**:

1. **Given** an install, **When** the operator runs `sesh agent add
   --features web --owner ana`, **Then** the agent has scripts, the
   entry carries no `scripts` line, and the command says it may send
   scripts and how to turn them off.
2. **Given** that agent, **When** `sesh up` runs, **Then** it writes an
   executor and an `exec-<agent>` network for it and the gateway's
   executor listener on that network.

### User Story 2 - The operator turns scripts off (Priority: P1)

**Acceptance Scenarios**:

1. **Given** an install, **When** the operator runs `sesh agent add …
   --no-scripts`, **Then** the agent has no scripts, the entry says
   `scripts = false`, and the command says it gets no executor.
2. **Given** an agent with scripts, **When** the operator runs `sesh
   agent set <id> --scripts off` and `sesh up`, **Then** it is no
   longer offered `execute`, its executor and network are removed, and
   a script from it is refused and audited.

### User Story 3 - The eval measures the default (Priority: P2)

**Acceptance Scenarios**:

1. **Given** an install, **When** the operator runs `sesh eval`,
   **Then** its agent has scripts and an executor, and the run records
   `scripts: true`.
2. **When** they run `sesh eval --no-scripts`, **Then** it runs with
   direct tools only, records `scripts: false`, and `sesh eval compare`
   says the two ran differently.

### Edge Cases

- An entry that says `scripts = true` is read the same as one without
  the line.
- `sesh agent add --scripts` is refused as an unknown flag.
- An agent whose scripts are off has no executor; the doctor fails an
  executor running for it, as before.

## Requirements

### Functional Requirements

- **FR-001**: An agent entry without a `scripts` line MUST have
  scripts; only `scripts = false` is written.
- **FR-002**: `sesh agent add` MUST give scripts unless `--no-scripts`
  is given; `--scripts` MUST NOT be accepted.
- **FR-003**: `sesh agent add` MUST say whether the agent may send
  scripts and, when it may, how to turn them off.
- **FR-004**: `sesh agent set <id> --scripts on|off` MUST work as
  before; only the operator sets the grant.
- **FR-005**: Everything ADR 0044 d3 to d5 ties to the grant (the
  `execute` tool, the executor, its network, the executor listener,
  the refusal and its audit, the doctor's check) MUST follow the
  grant as before.
- **FR-006**: `sesh eval` MUST grant its agent scripts unless
  `--no-scripts` is given; `--scripts` MUST NOT be accepted; the run
  records which.
- **FR-007**: `sesh setup` MUST add its first agent with scripts, as
  `sesh agent add` does.
- **FR-008**: The constitution, ADR 0044's status, the README,
  `AGENTS.md` and `solutions-architecture.md` MUST say scripts are on
  unless turned off.

### Key Entities

- **Agent.scripts** (`agents.toml`): on unless `scripts = false`
  (`sesh_core::SCRIPTS_BY_DEFAULT`).

## Success Criteria

- **SC-001**: A new install's first agent is offered `execute` and has
  a healthy executor after `sesh up`, with no flag given.
- **SC-002**: `household_stack` and `strict_stack` each still prove one
  agent with scripts and one without, and pass.
- **SC-003**: `eval_stack` passes with the default run with scripts and
  the second with `--no-scripts`.

## Assumptions

- The choices under Clarifications are the owner's to change.
- Memory and start-up cost of one executor per agent is not measured
  here (no Docker where this was written); the reference Mac is where
  it matters (T012).
