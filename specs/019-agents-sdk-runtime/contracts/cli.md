# Contract: CLI (extends specs/016 contracts/cli.md)

```
sesh agent add <name> --owner <user> --connectors <list> [--runtime agents-sdk]
```

- `--runtime agents-sdk` is the only accepted value. Any other is
  refused, exit 1: `unknown runtime "<x>"; the agent runtime is agents-sdk`.
- On success it prints, as today, that the agent runs after the next
  `sesh up`.

## `sesh up`

- For each agent with a runtime: `agent <name> is up (agents-sdk, tools: the gateway's only)`.
- For an agent recorded with any other runtime value:
  `agent <name> moved to the agents-sdk runtime (its old runtime's data volume <volume> was removed after the backup)`.
  The backup is the pre-upgrade one (specs/017).

## `sesh doctor`, `agent-runtimes`

Passes with: `<n> agent runtime(s) healthy, no credential stored, tools: the gateway's only`.

Fails, one line per problem, naming the agent:
- `<agent> isn't running` / `<agent> is <state> <health>`;
- `<agent> has a credential in its stored data` (fix: restart it with
  `sesh up`, and report it: the runtime must never write one);
- `<agent>'s credentials aren't set` (fix: `sesh up`);
- `can't check <agent>'s stored data`.

The scan runs inside the runtime's container: it expands the values from
the container's own environment and searches `/data` and `/tmp` for each.

No value is ever printed.
