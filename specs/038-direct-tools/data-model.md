# Data Model: Direct tools, scripts by grant

Nothing is added to the database.

## Agent (`agents.toml`, `sesh_core::Agent`)

| Field | Type | Rule |
| --- | --- | --- |
| `scripts` | bool, default false | set only by `sesh agent add --scripts` and `sesh agent set --scripts on|off`; omitted from the file when false |

## Tool (derived, never stored)

| Field | From |
| --- | --- |
| `name` | `<feature id>_<action id>`; `execute` for the grant |
| `description` | the action's `about`, plus "May ask the person." when it can ask |
| `inputSchema` | the action's declared input; `{"type":"object"}` when it declares none |

Rules: a feature id holds no underscore; names are unique over the
registry (`declare::check`).

## Eval run (`sesh eval`'s saved run)

| Field | Type | Rule |
| --- | --- | --- |
| `scripts` | bool, default false | true when run with `--scripts`; printed by `show` and `compare` |
