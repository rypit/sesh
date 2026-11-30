# Data model: Open WebUI hardening

No new stored data. Three in-code tables and one audit row shape.

## Plain reply (relay, R1)

What the relay forwards from a runtime's reply. Everything else is
dropped.

| Part | Kept as |
|---|---|
| `id`, `object`, `created`, `model` | strings / number, as sent |
| `choices[].index` | number |
| `choices[].delta` (stream) or `.message` (non-stream) | only `role`, `content`, `reasoning_content`, each a string |
| `choices[].finish_reason` | string or null |
| `usage` | only numeric fields |
| `error` | `{message: string}` |
| `data: [DONE]`, SSE comments | as sent |

**Dropped kinds** (for the audit row): `event:<type>`, `tool_calls`,
`selected_model_id`, `images`, `annotations`, `response_item`, `other`.

## Dropped-content audit row

One row per kind dropped from one reply, written when the reply ends:

| Field | Value |
|---|---|
| `agent` | the agent |
| `connector` / `method` | `chat` / `relay` |
| `outcome` | `dropped` (a new value: not a refusal of the agent's calls, so the doctor's refusal warning doesn't count it) |
| `reason` | `dropped runtime content` |
| `args_summary` | `{"kind": "<kind>", "count": <n>}` |

`kind` is on ADR 0016's list of non-personal fields; no content is kept.

## Pin (`webui::PINS`, R3)

| Field | Meaning |
|---|---|
| `env` | Open WebUI's environment variable |
| `value` | the pinned value (`False` or `[]`) |
| `config_key` | where `/api/config` or the admin API reports it, if anywhere |
| `principle` | the constitution principle it serves (II, IV, VI or VII) |
| `reason` | one line, shown by `sesh doctor` when it fails |

## Model entry meta (R4)

Written by `sesh up` on each agent's entry and `agent-main`:

```json
{"capabilities": {"builtin_tools": false},
 "builtinTools": {"<each v0.13.5 category>": false}}
```
