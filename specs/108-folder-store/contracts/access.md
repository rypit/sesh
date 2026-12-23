# Contract: roles and sharing

## Rights

| Who | On their own volume | On a folder shared with them |
| --- | --- | --- |
| The owner (a person) | everything, on their cards | n/a |
| The owner's agents | read and write everything, by default; only read where the owner set a folder read-only to agents | n/a |
| A grantee (a person) | n/a | `reader`: read and versions; `editor`: also add, edit, forget, on the folder's card |
| A grantee's agents | n/a | the least of the grantee's role, the grant's `agents` (`none`, `read`, `ask`, `write`) and the folder's agent setting; under `ask` every change waits for the owner's yes |
| Anyone else | nothing; the folder answers as unknown | nothing |

No folder is read-only to agents unless the owner sets it. Any folder
can be shared,
`memory/` included; shared memory is searched, labeled as the owner's,
never loaded as the grantee's own.

## Grants

`folder_grants` (core): owner, folder path digest, grantee, role,
agents, created_at. Changed only by the owner on the folder's card, or
by the operator:

- `sesh share add <owner> --folder <path> --with <person> --role reader|editor --agents none|read|ask|write`
- `sesh share list|revoke <owner>`
- `sesh folder agents <owner> --folder <path> read|write`

No tool reads or writes a grant or an agent setting.

## `ask`

A grantee's agent's change under `ask` becomes an ask to the folder's
owner, through the core's asks (`core/asks.rs`), delivered on the
owner's channel, never the grantee's: a card with the file, the diff,
the version it was made on, the agent and its person. On yes the change
is made in the owner's scope as the grantee's; on no or a lapse it isn't.
The agent's call answers that it waits, and its run is told the outcome,
as any ask's is. No standing rule covers it.

## How a shared folder is reached

The core resolves a path for an actor (person or agent): its own volume
first; otherwise a grant to the actor's person on the owner's folder,
looked up through one function the gateway's login may call
(`grants_for(grantee)`), which returns only grants to that grantee. The
action then runs in a transaction for the folder's owner, as every
transaction is for one owner (core/data.rs), with the actor recorded.

## In the grantee's chats

To settle with pull request 4. Was: a shared topic as an entry in the
grantee's agent's model list. Topics are a chat's name since pull
request 3b (contracts/topics.md), so no topic is a picker entry; a
grantee's chat of the same name is one way, a card another. Whichever
it is, the relay checks the grant on every turn.
