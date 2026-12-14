# Spec: Agent ids are UUIDs; names are the person's

- **Feature**: 075-agent-ids
- **Date**: 2026-12-14
- **Decision**: ADR 0073; the owner's "agent ids should be uuids, and the
  names should be whatever people want to call them"

## Why

An agent's id was a slug the operator chose and had to keep unique
across the install, beside a display name that defaulted to `sesh`. Two
people who both want an agent called `sesh` needed two invented ids,
and the operator had to keep the id and the name apart.

## User stories

1. **Adding an agent asks for no id.** `sesh agent add --owner ana
   --features web,memory` adds an agent called `sesh` with a new UUID
   and prints both; `--name "Max"` names it otherwise.
2. **Two people can both have `sesh`.** Ben adds his own `sesh`; both
   are listed, each under its owner. Ana can't add a second agent called
   `sesh` (or `Sesh`).
3. **The operator names an agent as `ana/sesh`.** `sesh agent set
   ana/sesh --name Max`, `sesh agent remove ana/max` and `sesh audit
   --agent ana/max` work; so do the id and its first 8 characters or
   more. A reference that fits two agents is refused with both.
4. **A rename changes only the name.** The id, token, containers,
   networks, keys and data stay; the chat shows the new name after
   `sesh up`.
5. **The chat shows the name.** Open WebUI lists each agent by its name
   under its UUID model id; the identity block, cards and notifications
   name it, never by its id.

## Requirements

- FR-001 `Agent` has `id` (a lowercase hyphenated UUID) and `name`
  (required); `display_name` is gone. `AgentsFile::validate` refuses an
  id that isn't a UUID, a repeated id, a name that breaks its rule and
  a name repeated for one owner (ignoring case).
- FR-002 An `agents.toml` without ids is refused with how to start over.
- FR-003 `sesh agent add` takes no id; `--name` defaults to `sesh`. It
  prints the name, owner and id.
- FR-004 One resolver (`AgentsFile::find`) turns `<owner>/<name>`, an id
  or an id's start of 8 or more characters into one agent, or refuses
  with what it fits; `agent set`, `agent remove` and `audit --agent` use
  it.
- FR-005 `sesh agent set <agent> --name <name>` renames;
  `--display-name` and `--no-display-name` are gone.
- FR-006 The setting is `[gateway.identity] name_max_chars` (32; 64 at most).
- FR-007 `sesh setup` asks for the agent's name (default `sesh`), not an
  id.
- FR-008 Every name built from an id fits a DNS label (63).
- FR-009 What a person sees names the agent by its name only.
- FR-010 Every gateway column that holds an agent's id is a Postgres
  `uuid`; binding anything but an agent id to one is refused before the
  query runs (ADR 0073 d6).
