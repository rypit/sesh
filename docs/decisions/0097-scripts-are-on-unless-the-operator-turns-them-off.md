# 0097. Scripts are on unless the operator turns them off

- **Status**: Proposed
- **Date**: 2026-12-19
- **Feature**: specs/099-scripts-by-default
- **Supersedes / Amends**: amends ADR 0044 (decision 3: scripts are a
  grant, now on by default; decision 6: which way `sesh eval` runs by
  default; the consequence "a default install runs no model-written
  code"). ADR 0004 (decisions 2, 3) and ADR 0017, as ADR 0044 amended
  them, stand unchanged: an executor still exists only for an agent
  with scripts, and the executor port binds only on its network.

## Context

ADR 0044 made scripts (`execute`, Code Mode in a workerd executor) a
per-agent grant, off by default, and left whether they stay in sesh to
a measurement: `sesh eval` against `sesh eval --scripts` on a real
model (d6). That measurement hasn't been made on the reference Mac.

The owner, 2026-12-19, after asking how scripts work in sesh: "I think
scripts should be on by default". He has said sesh has no users yet
and that he isn't concerned with backwards compatibility (ADR 0043
d30).

What scripts give an agent: several calls in one model turn, where a
later call uses an earlier one's result without that result passing
through the model. Every call a script makes still runs through the
kernel, which alone authorises, scopes, asks and audits (ADR 0043 d5),
and counts against the run's call budget. An ask holds in the kernel,
not the executor. Nothing the kernel guarantees depends on the grant.

## Decision

1. **An agent has scripts unless its entry says `scripts = false`.** An
   entry in `agents.toml` without the line has them; the file writes
   only `scripts = false` (`sesh_core::SCRIPTS_BY_DEFAULT`). An agent
   already in the file without the line has scripts, and an executor,
   at the next `sesh up`. Nothing is migrated (ADR 0043 d30).
2. **`sesh agent add` gives scripts; `--no-scripts` adds an agent
   without them.** `--scripts` is gone (no alias). `sesh agent set <id>
   --scripts on|off` is unchanged, and only the operator sets it. `sesh
   agent add` says which way the agent was added, and how to turn
   scripts off. `sesh setup` adds its first agent as `sesh agent add`
   does, and asks nothing more.
3. **The grant governs what it governed.** ADR 0044 d3 to d5 hold as
   written for an agent with scripts: it is listed `execute`; it has an
   executor and an `exec-<agent>` network, written by `sesh up`; the
   gateway binds its executor port only on those networks; `execute`
   from an agent whose scripts are off, or a `/call` for one, is
   refused and audited. The doctor's `executors-healthy` check expects
   an executor for each agent with scripts and none for any other.
4. **The eval follows the install.** `sesh eval` grants its agent
   scripts, and `sesh eval --no-scripts` runs it without them, so a
   result describes what a default install does. A run still records
   which way it ran and `sesh eval compare` still says when two differ:
   ADR 0044 d6's measurement is made the same way, from the other side.
   Whether scripts stay in sesh at all is still decided from it.

## Alternatives

- **Leave them off (ADR 0044 as it is).** A default install runs no
  model-written code and has no executor. Not chosen: the owner wants
  them on.
- **On for new agents only.** `sesh agent add` writes `scripts = true`;
  an entry without the line stays off, so an agent already in the file
  keeps what it has. Two meanings of an absent line, kept for agents
  that don't exist yet (no install has users). Not chosen; an open
  choice for the owner.
- **On only for an agent with a runtime.** The eval's and the tests'
  identity-only agents would stay off. A second rule for one switch.
- **Keep `sesh eval` without scripts by default.** The eval would keep
  measuring the direct path first, as ADR 0044 d6 set it out, but its
  default result would no longer be what a default install does. An
  open choice for the owner.
- **Decide from the measurement first.** Run `sesh eval` and `sesh
  eval --scripts` on the reference Mac's model before turning scripts
  on. The order ADR 0044 d6 set out. The owner chose the default ahead
  of it; the measurement still decides whether scripts stay.

## Consequences

- **Model-written code runs by default.** Every agent's model can send
  JavaScript, run in a workerd isolate with no environment, filesystem,
  process or network access (ADR 0004). An escape from the isolate is
  now reachable on every install, not only one where the operator chose
  it. `@cloudflare/codemode` is still marked experimental. Constitution
  I is reworded (4.0.1 → 4.0.2, PATCH): the executor is untrusted
  exactly as before, and exists for every agent with scripts.
- **An executor per agent, always running.** Each agent with scripts
  has an executor container (`mem_limit: 512m`, `pids_limit: 256`), an
  internal `exec-<agent>` network, and a gateway listener on it. Its
  memory at rest wasn't measured here; on the reference Mac it comes
  out of the same unified memory the inference server uses. Each
  network takes one of Docker's address pools (sesh already needs
  `default-address-pools` of /24s).
- **`sesh up` starts more.** The executor's health check allows a 60
  second start; `sesh up` on a new install waits for one executor per
  agent beside everything else.
- **One more tool, not a new shape.** The direct tools stay exactly
  as ADR 0044 d1 lists them, and `search` and `describe` don't come
  back. An agent with scripts is listed one more tool, `execute`, whose
  scripts call the same tools as `feature.action(input)`. `execute` and
  the identity block's line about it are on every turn of every agent, and a small local model may
  write a script where a direct call would do, and fail at it. The
  eval says which happens for a model; `--scripts off` is the answer
  for one that does worse.
- **The eval's executor runs by default**, so a default `sesh eval`
  starts one more container than before.
- The stack tests turn scripts off for the agent each group needs
  without them (`Stack::deny_scripts`), where before they granted them
  to the agent that needed them; `household_stack` and `strict_stack`
  each still prove one agent with scripts and one without, and the
  inference stack's tiny models are tried on direct calls.
- No component, network or module reaching a component is added, so
  the component map in `crates/sesh-cli/tests/principles.rs` and the
  architecture diagram are unchanged; `solutions-architecture.md`, the
  README and `AGENTS.md` say scripts are on unless turned off.
