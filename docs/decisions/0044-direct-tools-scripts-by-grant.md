# 0044. An agent's tools are MCP tools; scripts are a grant

- **Status**: Accepted
- **Date**: 2026-12-05
- **Feature**: specs/038-direct-tools
- **Supersedes / Amends**: ADR 0004 (decision 2: the gateway starts an execution only for an agent granted scripts; decision 3: an executor per granted agent, not per agent), ADR 0017 (the executor port is bound only where an executor exists), ADR 0043 (decision 3: the agent's surface)
- **Amended by**: ADR 0045 (decision 1; a feature's id may hold underscores, and a tool's name is looked up, not split), ADR 0078 (a call runs in the run it names), ADR 0097 (decisions 3, 6: scripts are on unless the operator turns them off, and `sesh eval` follows)

## Context

Since ADR 0004 an agent has three MCP tools, `execute`, `search` and
`describe`, and does everything by writing a script that the executor
runs (Code Mode). Every call a script makes comes back to the gateway
and runs through the kernel, which alone authorises, scopes, asks,
audits and executes (ADR 0043 d5). An ask holds in the kernel, not in
the executor. So Code Mode is a way to reach `Kernel::act`, and nothing
the kernel guarantees depends on it.

What it costs:

- sesh runs model-written code for every agent. ADR 0004 exists to
  contain that: isolates in one process, no CPU limit under local
  workerd, a deadline and a restart enforced from outside.
- one executor container and one network per agent, a supervisor, a
  capability per execution, a second port on the gateway, and their
  rows in the layout, the minimum versions and the doctor.
- `@cloudflare/codemode` is an adopted component still marked
  experimental.
- a small local model must write correct JavaScript to do anything at
  all, where it could make a tool call its engine can constrain to a
  schema.

What it gives: several calls in one model turn, where a later call uses
an earlier one's result (`files.list`, then `files.read` of the match)
without that result passing through the model.

An agent granted every feature is offered 43 actions, about 20 KB of
names, words and schemas, and usually fewer, since it is granted only
some. That is a tool list a turn's budget can carry (specs/030).

## Decision

1. **An agent's tools are MCP tools, one per offered action.** The
   gateway's `tools/list` for an agent is the actions of its granted,
   registered features that are offered as tools in its run's kind
   (`agents::offered`, unchanged). A tool's name is
   `<feature>_<action>`, split at the first underscore (so a feature's
   id holds none and is not `execute`; the conformance walk checks),
   its description the action's own words, its input schema the
   action's declared arguments. Nothing else is
   listed: `search` and `describe` are gone (ADR 0043 d30, no alias).
2. **A tool call is one `Kernel::act`** as the calling agent in its run
   in progress. It needs no capability: the agent's token on the agent
   port is the whole authority, as it already is for `execute`. The
   reply is the action's result under the untrusted header, with the
   core's words about its effects and the agent's notices. An ask holds
   in the kernel and is pointed at by URL elicitation, as today.
3. **Scripts are a grant, off by default.** An agent whose
   `agents.toml` entry says `scripts = true` (`sesh agent add
   --scripts`, `sesh agent set <id> --scripts on|off`) is also listed
   one more tool, `execute`. A script reaches exactly the tools the
   agent is listed, as `feature.action(input)` with the same inputs,
   through the executor, a capability and `/call` as ADR 0004 says.
   Only the operator sets the grant.
4. **An executor exists only for an agent granted scripts.** `sesh up`
   writes an executor and its network only for those agents; the
   gateway binds its executor port only on those networks, and nowhere
   when there are none. `execute` from an agent without the grant, or a
   `/call` for one, is refused and audited.
5. **Both paths are the agent's one surface.** A direct call and a
   script's call are the same actor in the same run; the kernel does
   not know which it was. The
   conformance walk drives the tool surface through the direct path;
   the script path keeps its own tests (ADR 0004's negative tests).
6. **The eval measures the grant.** `sesh eval` runs its agent without
   scripts; `sesh eval --scripts` runs it with them, and the run
   records which, so `sesh eval compare` shows the difference for a
   model. Whether scripts stay in sesh at all is decided from that, in
   a later ADR.

## Alternatives

- **Remove Code Mode now.** The smallest result and the strongest
  security position. Not chosen yet because nothing measured says what
  a real model loses without composition; decision 6 produces that
  measurement, and the grant keeps a default install free of
  model-written code meanwhile.
- **Keep `execute` for every agent beside the direct tools.** Every
  cost above stays for every agent, and a second surface is added.
- **Progressive disclosure: `search`, `describe` and one generic
  `call`.** Saves context when the list is large. The list is not
  large, and a generic `call` gives up the schema a small model's
  engine can hold it to. It can be added over the same list if the
  features outgrow a context limit.
- **Leave it as it is.** Every agent must write code to act, and every
  install runs it.

## Consequences

- A default install runs no model-written code and has no executor
  container, executor network or executor port.
- A chain of dependent calls costs one model turn per step for an agent
  without scripts, and each result reaches the model. An action that
  returns much must fit a turn (the runtime's `fitted`, specs/030).
- The tool list counts against each turn's budget; a test bounds the
  whole registry's list at 48 KiB (`MAX_TOOL_LIST_BYTES`; 32 KiB until
  specs/041 added `google_mail`, 40 KiB until specs/045 added
  `google_sheets`). As the runtime counts (three bytes a token,
  specs/030), every feature's tools are at most about 16,400
  tokens: a chat model with an 8,192-token window can't carry them
  all, and its agent is granted fewer features. Stub mode's chat limit
  is 32,768 for that reason.
- The identity block, the gateway's MCP instructions, the stub's
  scripted conversations and every eval task speak in tool calls. The
  eval's "in one script" expectation becomes "in one turn".
- Constitution I still names scripts and their executor as untrusted;
  its wording says "where an agent is granted them" (a PATCH).
- `docs/architecture/solutions-architecture.md` and its diagram show
  the executor as optional, per granted agent.
- New negative tests: a tool not offered in the run is refused and
  audited; `execute` without the grant is refused and audited; an
  install with no granted agent binds no executor port.
