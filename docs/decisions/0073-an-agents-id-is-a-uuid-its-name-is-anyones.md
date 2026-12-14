# 0073. An agent's id is a UUID sesh makes; its name is whatever the person calls it

- **Status**: Proposed
- **Date**: 2026-12-14
- **Feature**: specs/075-agent-ids
- **Supersedes / Amends**: amends 0031 d1 (the id is made by sesh, the
  display name becomes the agent's name)

## Context

ADR 0031 split an agent's name into an id and a display name, but the
operator still chose the id (`sesh agent add ana-main`), a slug of
a-z, 0-9 and - that had to be unique across the install. Most people
will want their agent called `sesh`, so the operator had to invent a
second name for every agent and keep the two apart. The owner decided
that agent ids are UUIDs, and names are whatever people want to call
them.

The id is in many places: the token's file, the agent's runtime,
browser and executor containers, its networks and the gateway's alias
on them, its keys in `secrets.env` and LiteLLM, the chat relay's path
and Open WebUI's model id, the audit log, runs and cards. The name is
only shown: the identity block, Open WebUI's model name, cards,
notifications and `sesh agent list`.

## Decision

1. **The id is a UUID sesh makes.** `sesh agent add` makes a random
   (version 4) UUID, written lowercase with hyphens; nobody types or
   changes one. `agents.toml` and the gateway refuse an agent whose id
   isn't one. Every place that named an agent by its id still does.
   The longest name built from it, `gateway-agent-<id>`, is 50
   characters, under DNS's 63 for a label.
2. **The name is the person's.** Every agent has a `name`: any text on
   one line, up to `name_max_chars` (32 by default, 64 at most), with no control
   characters and no spaces around it. `add` gives `sesh` unless
   `--name` says otherwise. The `display_name` field is gone, and with
   it `sesh agent set --no-display-name`.
3. **A name is unique per owner, not per install.** Two people can both
   have an agent called `sesh`; one person can't have two, ignoring
   case, so their chat's agent picker never shows the same name twice.
4. **The operator names an agent by `<owner>/<name>` or its id.**
   Every command that takes an agent (`agent set`, `agent remove`,
   `audit --agent`) takes `ana/sesh` (the name ignoring case), the
   whole id, or at least 8 of its first characters if only one agent's
   id starts so. Anything that fits more than one agent is refused with
   the agents it fits.
5. **Built fresh.** An `agents.toml` from before this has no `id`; the
   gateway and the CLI refuse it with how to start over (remove the
   file and the `agents` folder, then add the agents again). Nothing is
   migrated (ADR 0043 d30; sesh has no installs to keep).
6. **The database keeps the id as a `uuid`.** Every gateway column
   that holds an agent's id (`agent` in the core's tables and in each
   feature's) is a Postgres `uuid`, so Postgres itself refuses anything
   else. The gateway binds and reads one only through `AgentRef` and
   `AgentId` in `core/data.rs`, which turn the agents file's lowercase,
   hyphenated text into the 16 bytes and back, and refuse text that is
   not such an id before a query runs. A column with no agent (an
   action by the person, the operator or the core) stays NULL.

## Consequences

- The operator never invents an id, and an agent's name can change
  without changing anything that runs.
- Lists show the id; `sesh agent list` puts the name and the owner
  first so the id needn't be read.
- Container and network names are longer and unreadable to a person;
  `docker ps` needs `sesh agent list` beside it.
- A mistake that puts a name, a label or a feature's own text in an
  agent column fails at once, in a test, not later in a lookup that
  finds nothing. Raw SQL that reads such a column as text casts it
  (`agent::text`).
- Nothing changes for whom an agent acts or what it may reach: the
  gateway still derives every scope from the agent's owner.
- A person's phone notification and their status page name the agent
  by its name alone, no longer with its id beside it: they go only to
  the agent's owner, among whose agents the name is unique. `sesh
  audit` prints `<owner>/<name>` for a row's agent when it is still
  listed, and the id otherwise.
- The principles test no longer lists who may read the display name:
  nothing can key by a name that repeats across owners, and only the
  id, a UUID, is ever looked up.
