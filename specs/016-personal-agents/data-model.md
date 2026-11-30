# Data model: Personal agents only

## Agent (`gateway/agents.toml`)

`owner` is required and must name a user. There is no default and no built-in owner (research R9).

## User (`gateway/users.toml`, extends specs/005)

| Field | Type | Set by | Notes |
|---|---|---|---|
| `name` | string | `sesh user add` | unchanged |
| `topic` | string | `sesh user add` | unchanged |
| `email` | string, optional | `sesh user add --email`, `sesh user link`, cleared by `sesh user unlink` | lower-cased, trimmed, one `@`; unique across users |
| `webui_id` | string, optional | `sesh up` only | the Open WebUI account id with that email, or absent when none was found; unique across users; requires `email` |

**Rules:**
- Older files, without the new fields, load unchanged.
- `UsersFile::validate` refuses a duplicate email, a duplicate `webui_id`, or a `webui_id` without an `email`. The gateway reads an invalid file as no users, so personal chats are refused (fail closed).
- `UsersFile::by_webui_id(sub) -> Option<&User>`.
- Changing or clearing the email clears `webui_id`, so a stale id never outlives its link.

## Chat access (in memory, `relay.rs`)

```text
enum Access { Forward, Refuse(&'static str /* reason */, Option<String> /* tried-as user */) }
fn chat_access(agent: &Agent, sub: Option<&str>, users: &UsersFile) -> Access
```

| Agent owner | `sub` | Maps to | Decision | Reason |
|---|---|---|---|---|
| ana | none or invalid | — | Refuse | `no verified user` |
| ana | an id | no user | Refuse | `not the owner (unknown account)` |
| ana | an id | ben | Refuse | `not the owner (ben)` |
| ana | an id | ana | Forward | — |
| ana (with no `webui_id`) | any | — | Refuse | `not linked` |

## Model grants (Open WebUI, written by `sesh up`)

| Model id | Grants |
|---|---|
| `agent-main` | everyone (`user`, `*`, `read`) |
| a runtime agent owned by a linked and found user | that user's `webui_id`, `read` |
| a runtime agent owned by anyone else | none |

## Audit row (a refusal; existing `audit::Entry`)

`agent=<agent>`, `connector=chat`, `method=relay`, `args_summary={}`, `outcome=refused`, `reason=<reason above>`. No content, no Open WebUI id.
