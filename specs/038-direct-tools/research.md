# Research: Direct tools, scripts by grant

## R1. A tool's name

- **Decision**: `<feature>_<action>`, split at the first underscore.
  `declare::check` refuses a feature id with an underscore; the name
  `execute` can't collide (it has none).
- **Rationale**: OpenAI-compatible engines accept only
  `[A-Za-z0-9_-]` in a function name, so a dot is out; feature ids are
  single words today and action ids already use underscores
  (`set_notifications`).
- **Alternatives**: `feature.action` (refused by engines);
  `feature__action` (uglier, and nothing needs it).

## R2. A direct call

- **Decision**: `Surface::direct` in `core/agents/mcp.rs`: the agent's
  record, its run in progress (none: an error, nothing runs), then
  `Kernel::act(Kernel::agent_in(agent, run), feature, action, args)`.
  No capability. The reply is `UNTRUSTED_HEADER`, then
  `{"result": …, "told": […], "notices": […]}` (the last two only when
  there are any), cut to `max_result_bytes`. A refusal is a tool error
  carrying the kernel's message.
- **Rationale**: the kernel already refuses and audits an unknown
  feature or action, a feature not granted and a tool not offered in
  the run's kind; `Outcome` already carries `told` and `notices`. The
  agent's token on the agent port is the authority `execute` has today.
- **Asks**: the wait for the person is inside `Kernel::act`
  (`Settings::hold`). The loop that points a URL-elicitation client at
  a new ask is shared by `execute` and `direct`.

## R3. The grant

- **Decision**: `Agent.scripts: bool` (`#[serde(default)]`, not written
  when false). `sesh agent add --scripts`, `sesh agent set <id>
  --scripts on|off`. The gateway reads it from the directory at each
  request: `tools/list` adds `execute`; `Surface::execute` and
  `Surface::call` refuse and audit without it.
- **Rationale**: the agents file is the operator's, read again when it
  changes; no agent can write it.
- **Alternatives**: a pseudo-feature `scripts` in `--features` (a
  feature is something with actions; this is a property of the surface,
  and the core names no feature).

## R4. No executor without the grant

- **Decision**: `up/compose.rs` writes `executor-<n>` and `exec-<n>`
  only for granted agents; `executor_listen` lists only those;
  `sesh up` starts only those; the doctor's `executors-healthy` and
  network check expect only those. With an empty `executor_listen` the
  gateway binds no executor listener (`ports::plan`).
- **Minimum versions**: workerd's probe runs in whichever `executor-`
  and `runtime-` services exist; a stack with neither still checks the
  lockfiles' pins in the unit test.

## R5. The stub

- **Decision**: each scripted step is a plan: the script it always was,
  and its direct calls. When the request offers `execute`, the stub
  sends the script; otherwise the plan's calls: independent ones in one
  assistant message, a call that needs an earlier result in the next
  turn, with its arguments read from that result. The scripted
  conversations count steps, not tool results, so a chain of two calls
  is still one step.
- **Rationale**: the same conversations then prove both paths, and
  `sesh eval --scripts` passes in stub mode with no second suite.
- **Tool names**: the runtime prefixes the gateway's tools; the stub
  finds an offered tool by the end of its name, as it already finds
  `execute`.

## R6. The eval

- **Decision**: "the calls in one script" becomes "the calls in one
  turn": an audit row is labelled with the model turn whose tool calls
  made it (one mark after each batch, where there was one after each
  call). A task's setup is a list of direct calls. `sesh eval
  --scripts` grants the eval's agent and adds its executor to the eval
  project; the saved run records `scripts`, and `show` and `compare`
  print it. `SUITE_VERSION` is bumped.
- **Rationale**: with one script per turn, a turn and a script are the
  same thing, so the granted run scores as before.

## R7. The size of the list

- **Decision**: `agents::MAX_TOOL_LIST_BYTES`, checked by a unit test
  over an agent granted every registered feature in a chat's run. Set
  from the measured size with room for growth.

## R8. Stack groups

- **Decision**: every group's agents are ungranted except in one group,
  where a granted and an ungranted agent stand side by side:
  the granted one composes two calls in a script, the other's `execute`
  is refused and it has no executor. Steps that prove ADR 0004's
  negative tests on a live executor move to the granted agent.

## Clarifications taken as assumptions

- No call cap for direct calls (spec, Assumptions).
- The grant is proved in an existing group (spec, Assumptions).
