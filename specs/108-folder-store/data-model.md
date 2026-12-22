# Data model: Each person has a folder

## On the volume (per person)

- **Text file**: path (contracts/folder.md), text, version (blob id).
- **History**: one branch, first-parent commits; each commit's message
  is the core's fixed words (action, who, place), its time the change's.

## In Postgres (owner column, forced row-level security)

| Table | Columns | Notes |
| --- | --- | --- |
| `folder_changes` (core) | id, owner, topic (or none), path_digest, from_version, to_version, action, state (`started`, `done`, `failed`), at | R4. No path, no text. |
| `folder_versions` (core) | owner, path_digest, version, who (agent uuid or none), place (`chat`, `schedule`, `job`, `card`, `operator`), run, at | What the cards show of a file's versions without reading git each time; rows of forgotten versions are rewritten with the new ids. |
| `index_items` (core, existing) | kind `memory` items keyed by path digest | R5. |
| `files` (existing) | unchanged; `withheld` (`''`, `secret`) added | FR-031. |
| `schedules` (existing) | definition columns (name, request, trigger, recipe) go; firing state stays; `path_digest` added | FR-042. |
| `folder_grants` (core) | owner, folder_digest, grantee, role (`reader`, `editor`), agents (`none`, `read`, `ask`, `write`), created_at | FR-081; read by others only through `grants_for(grantee)`. |
| `folder_settings` (core) | owner, folder_digest, agents (`read`, `write`) | FR-082. |
| `topics` (topic feature) | owner, slug, name, created_at | FR-070; ownership on the topic, room for a second member later. |
| `jobs`, `job_steps` (existing) | unchanged; the plan file is written from them | FR-040. |

## Gone

`memories`, `memory_changes`, `job_recipes` (built as if fresh: no
migration, ADR 0043 d30).

## Settings

| Key | Default | Feature |
| --- | --- | --- |
| `profile_max_words` | 300 | memory |
| `index_max_lines` | 100 | memory |
| `profile_max_facts`, `profile_max_chars` | removed | memory |

## Audit rows

Every change: the action, who, where, the path's digest, the outcome.
Never a path, never text. A forget's row also says that it rewrote
history and how many versions.
