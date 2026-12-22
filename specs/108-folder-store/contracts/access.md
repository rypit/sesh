# Contract: roles and sharing

## Rights

| Who | On their own volume | On a folder shared with them |
| --- | --- | --- |
| The owner (a person) | everything, on their cards | n/a |
| The owner's agents | read; write where the folder's agent setting is `write` | n/a |
| A grantee (a person) | n/a | `reader`: read and versions; `editor`: also add, edit, forget, on the folder's card |
| A grantee's agents | n/a | the least of the grantee's role, the grant's `agents` (`none`, `read`, `write`) and the folder's agent setting |
| Anyone else | nothing; the folder answers as unknown | nothing |

`plans/` is always `read` for agents. Top-level `memory/` is never
shared (proposed).

## Grants

`folder_grants` (core): owner, folder path digest, grantee, role,
agents, created_at. Changed only by the owner on the folder's card, or
by the operator:

- `sesh share add <owner> --folder <path> --with <person> --role reader|editor --agents none|read|write`
- `sesh share list|revoke <owner>`
- `sesh folder agents <owner> --folder <path> read|write`

No tool reads or writes a grant or an agent setting.

## How a shared folder is reached

The core resolves a path for an actor (person or agent): its own volume
first; otherwise a grant to the actor's person on the owner's folder,
looked up through one function the gateway's login may call
(`grants_for(grantee)`), which returns only grants to that grantee. The
action then runs in a transaction for the folder's owner, as every
transaction is for one owner (core/data.rs), with the actor recorded.

## In the picker

A shared topic appears in the grantee's agent's model list as
`<agent alias>.shared.<owner digest>.<slug>`, named "<topic> (<owner's
name>)". The relay checks the grant on every turn.
