# Data model: Each person has a folder

## On the volume (per person)

- **Text file**: path (contracts/folder.md), text, version (blob id).
- **History**: one branch, first-parent commits; each commit's message
  is the core's fixed words (action, who, place), its time the change's.

## In Postgres (owner column, forced row-level security)

| Table | Columns | Notes |
| --- | --- | --- |
| `folder_changes` (core) | id, owner, feature, top, path_digest, from_version, to_version, action, state (`started`, `done`, `failed`), at, ended_at | R4. No path, no text. |
| `folder_versions` (core) | id, owner, path_digest, version, agent (uuid or none), place (`chat`, `schedule`, `job`, `card`, `operator`, `core`), run, at | What the cards show of a file's versions, and the listing's times, without reading git each time. |
| `index_items` (core, existing) | kind `memory` items keyed by path digest | R5. |
| `files` (existing) | `withheld` (`''`, `secret`, `fine`, `moved`) and `moved` (how many values were kept in secrets) added | FR-031 to FR-033; a moved value's secret is named `FILES__FOUND__F<digest of the file id>_<n>`. |
| `schedules` (existing) | definition columns (name, request, trigger, recipe) go; firing state stays; `path_digest` added | FR-042. |
| `folder_grants` (core) | owner, folder_digest, grantee, role (`reader`, `editor`), agents (`none`, `read`, `ask`, `write`), created_at | FR-081; read by others only through `grants_for(grantee)`. |
| `folder_settings` (core) | owner, folder_digest, agents (`read`, `write`) | FR-082. |
| `topics` (topic feature) | owner, slug, name, created_at | FR-070; ownership on the topic, room for a second member later. |
| `jobs`, `job_steps` (existing) | unchanged; the plan stays here, with no file (owner: "Drop plans/") | FR-040. |

## Gone

`memories`, `memory_changes`, `job_recipes` (built as if fresh: no
migration, ADR 0043 d30).

## Settings

| Key | Default | Feature |
| --- | --- | --- |
| `profile_max_words` | 300 | memory |
| `profile_max_facts`, `profile_max_chars` | removed | memory |

## Audit rows

Every change: the kernel's row for the action (who, where, the
outcome). Never a path, never text; a commit's message is fixed words.
