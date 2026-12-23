# Analysis: spec, plan and tasks (speckit-analyze, 2026-12-22)

Read-only pass over spec.md, plan.md, tasks.md and the contracts, then
the fixes it called for were made in the same commit.

## Coverage

| Requirement | Tasks |
| --- | --- |
| FR-001 to FR-004 | T010, T013, T015, T020 |
| FR-005 | T012 |
| FR-006 | T014 |
| FR-010 to FR-012 | T020, T021 |
| FR-013 to FR-015 | T030, T031 |
| FR-016 | T022 |
| FR-020, FR-022 | T040, T041 (plain edit, owner 2026-12-22) |
| FR-021 | T042 |
| FR-030 to FR-032 | T050 to T052 |
| FR-040, FR-041 | T060, T061 |
| FR-042, FR-043 | T070, T070a, T071 |
| FR-050 to FR-052, FR-055, FR-056 | T002 to T005, T007, T008, T024 |
| FR-053, FR-054 | T004a |
| FR-070 to FR-076 | T090 to T093 |
| FR-080 to FR-088 | T100 to T106, T103a |
| FR-060 | T017 |
| FR-061 | T024 (inject-memory, inject-profile), T030 |
| FR-062 | T016 |
| SC-001, SC-002 | T009, T082 (the owner's runs) |
| SC-003 | T044 |

Every edge case has a task: removal (T015), a full volume (T013), a
restart mid-change (T014), two agents (T013), bad paths (T012),
instructions in a file (T024), text in two files (T042), a cap that
can't be met (T020), a removed topic's open chat and a repeated name
(T090, T091).

## Findings, fixed

1. **Seeding** (high): FR-055 said "operator command", but main has no
   operator command that saves a memory. Now the harness calls the
   build's own save action, as `inject-memory` does today.
2. **Pre-turn size** (high): main adds at most 4,000 characters; a full
   profile.md and index.md together pass that, which would grow every
   turn's text. Settled by the owner dropping index.md: FR-013 now adds
   the profile, recall, then the file names, cut from the end.
3. **A test of model behavior in a gateway test** (medium): "a fact
   about dad lands in his file" is the model's choice; the gateway test
   now checks the file list, and `bench-recall-person` measures the rest.
4. **index.md** (medium): first fixed by giving `memory.add` a `line`;
   then the owner dropped index.md (2026-12-22), and the core lists the
   file names instead.
5. **Uncovered edge cases** (medium): a full volume and a forget whose
   text is in two files gained tests (T013, T042).

## Findings, left for the owner

- The no open choices in plan.md.
- Settled 2026-12-22: no bars, no baseline, no CI bench group (the
  owner: measure for comparison only).

## The Doc's decisions

| Decision (2026-12-22) | Here |
| --- | --- |
| Hard forget | replaced by the owner, 2026-12-22: a forget is a plain edit, no history rewrite (US4, FR-020 to FR-022) |
| Secrets in uploads | US5, FR-031, FR-032 |
| Schedules as files | US7, FR-042 |
| No sharing yet, room for it | superseded by the owner, 2026-12-22: sharing with roles is in (US9); memory/ shareable too (owner: "Allow sharing") |
| Topics (Doc's layout) | US8, FR-070 to FR-076 (owner: "Include them") |
| Edits name the version | FR-003 |
| Caps | FR-011 |
| Recall proven with evals | US1, FR-050 to FR-056: measured against main; the owner judges, no bar |
| LiteLLM dropped | out (its own spec) |
| Spec 103 checked against this | done before; PR 246 merged |
| Required features ADR | out (its own ADR) |
| Scripts stay throwaway | unchanged |
| Open WebUI later | stays (owner, 2026-12-22) |
| Lifecycle events | out as a mechanism; FR-006's intents cover this spec's need |
| One volume per person, git | FR-001, FR-002, research R1 to R3; choice 4 |
| Git for text only | FR-002 |

## After the owner's answer on volumes (2026-12-22)

- Sharing changes constitution principle IV ("nothing is shared between
  users"): T100 amends it (MAJOR) with an ADR, before any sharing code,
  and the pull request is a draft.
- Under `ask`, the folder's owner approves another person's agent's
  change. Principle IV says only an agent's own person approves what it
  does; T100's amendment covers this case too.

## Pull request 3: skills and schedules (speckit-analyze, 2026-12-22)

A second read-only pass, over what Phases 8 and 9 touch: US6, US7,
FR-040 to FR-049, plan D7 to D12, research R8, R12 and R13,
contracts/folder.md and contracts/tools.md, tasks T059 to T074, against
the constitution and the code as merged in pull request 2. The fixes it
called for are in the same commit.

### Coverage

| Requirement | Tasks |
| --- | --- |
| FR-040 | T060 |
| FR-041 | T062, T063 |
| FR-042 | T071, T072 |
| FR-043 | T070, T070a, T071, T072 |
| FR-044 | T059 (slug), T061, T063 |
| FR-045 | T062 |
| FR-046 | T059 (kept), T071, T072 |
| FR-047 | T059 (remove), T071 |
| FR-048 | T070a, T070b, T071 |
| FR-049 | T070 |
| FR-060 (the walk) | T062, T071 (both seeds), T063 and T072 (each new asking action's sample) |
| FR-061 | T062 (a skill is checked at each use), T071 (a request reaches a run as untrusted content, unchanged) |

Each scenario of US6 (1 to 6) and US7 (1 to 8) is named by a test in
T060 to T072. Each new edge case has one: two names, one file name
(T059, T062); a name of no letters (T059); a cancelled schedule's name
free again (T071); a restart between a one-off's firing and its run's
end (T071, through `kept`).

### Findings, fixed

1. **The tasks named no way to remove a file** (high): a one-off's file
   "goes when it fires" and a skill is removed, but `cx.folder` had no
   remove. T059 adds it, recorded like any change (plan D12).
2. **An ended schedule's card had nothing to read** (high): with the
   definition only in a file and the file removed, the card of a
   cancelled or ended schedule, and a run resumed after a restart, lost
   the name and request. The row now keeps the approved version and the
   folder reads it from history, for the feature that wrote it only
   (`kept`; FR-046, FR-047, T059).
3. **"Recipe" in the spec of jobs** (medium): specs/093 says recipe
   throughout and is history. This spec's words are skill; the code,
   cards, tool words, stub, eval and stack follow (T062, T073). No alias
   is kept (ADR 0043 d30).
4. **Skill counts had no home** (medium): FR-041 removes `job_recipes`,
   which held them, and US6 scenario 1 forbids a running job writing the
   folder. FR-045 keeps them in Postgres by path digest.
5. **The contract's `watch: <page id>`** (medium): there are no page ids;
   a watch is a public address read through the egress port, as today.
   The contract now says an address, looked at on `when`'s times
   (FR-048).
6. **`run:` with a body** (medium): the contract's example had both, and
   nothing reads the body when a skill runs. Now one or the other; both
   is a parse failure.
7. **The tool list** (medium): it stands 328 bytes under its bound, and
   three tools come (`job.skill`, `job.edit`, `schedule.edit`).
   `schedule.propose` loses three arguments for one, which pays for most
   of it; T063's test is the check, and words are shortened before the
   bound is raised (the bound's own rule).
8. **A plan's `Every`, `At`, `Days` on the ask card** (low): the core's
   card model draws them for one feature's arguments, which go. The
   block is drawn from `Runs` and a new `Times` (T072).
9. **The minimum interval** (low): FR-048 keeps `min_minutes`, checked
   on a line's next eight times; a line can't be checked for all time.

### Constitution

- **II, V**: `job.edit` and `schedule.edit` are changes that always ask,
  with no standing rule; `job.save` and removing stay the person's.
  Nothing new is reachable without the gateway.
- **IV**: every path comes from the transaction's owner; `kept` reads a
  version only for the feature and top folder whose change wrote it.
  The walk covers the new actions with another owner.
- **VI**: a skill's file and a schedule's request are text an agent
  wrote. A skill is a starting plan, shaped at each use; a request
  reaches its run under the same untrusted-content words as before. The
  scheduler reads only the version the person approved.
- **VIII**: `oncalendar` through `features/schedule/when.rs` alone, in
  the component map.
- ADR 0104 gains decisions 9 to 11 and amends ADR 0029 (a schedule's
  definition may change, by the person's yes to an edit) (T074).

### Left for the owner

The ten choices of plan.md, "Open, from pull request 3".

## Pull request 3b: topics (speckit-analyze, 2026-12-23)

A third read-only pass, over what Phase 10 touches after the owner's
answers of 2026-12-22 ("We use openwebuis chat names. If a user renames
the chat, the directory we maintain is also renamed to match. Directory
names are lower case slug versions of the chat title"): US8, FR-070 to
FR-078, plan D13 to D18, research R10 and R14, contracts/topics.md,
contracts/tools.md, tasks T090 to T097, against the constitution and
the code as merged in pull request 3. The fixes it called for are in
the same commit.

### Coverage

| Requirement | Tasks |
| --- | --- |
| FR-070 a topic is the slug of a chat's name | T091 |
| FR-071 the name read with the person's key; no topic before a name; the name never kept | T090, T091, T096 |
| FR-072 `topic/` in a memory path; no profile in a topic | T092, T095 |
| FR-073 the pre-turn order; a background run's topic | T091, T095 |
| FR-074 a search covers everything, a topic's hit under its full path | T095 |
| FR-075 only the chat's topic loads; an agent changes only its own | T094, T095 |
| FR-076 a rename moves the chat, and the folder when it alone has it | T093, T096 |
| FR-077 a folder outlives its chats | T093 (`a_deleted_or_renamed_chat_holds_no_folder_back`) |
| FR-078 the card lists topics' files | T095 |

US8's ten scenarios each name a test in T091, T093 or T095.

### Findings, fixed

| # | Kind | Finding | Fix |
| --- | --- | --- | --- |
| T1 | Conflict | The first session proposed a model-picker entry for each topic; the owner's answer replaces it, but the spec, plan summary, research R10, contracts/topics.md, the data model's `topics` table and the plan's source tree still said the picker. | Each rewritten; the old proposal kept once, as "was", where it explains a choice. |
| T2 | Conflict | US9 scenario 6 and 7, contracts/access.md and T105 put a shared topic in the grantee's picker. | Marked as pull request 4's to settle; the picker is gone from all three. |
| T3 | Gap | "Every chat's name is a topic" with FR-072 as first written would have put each chat's skills and schedules in a folder no other chat reads, and FR-074 would have hidden most of a person's memory from a search. | FR-072 keeps uploads, skills and schedules the person's own; FR-074 searches everything. Both are choices 6 and 8 for the owner. |
| T4 | Gap | Nothing said when a new chat gets its name: Open WebUI names it after the first reply, and its placeholder is in the interface's language. | FR-071: no topic before a reply, nor for "New Chat"; research R10. |
| T5 | Gap | Two chats of one name, then one renamed: "the directory is renamed" would take the folder from the other chat. | FR-076 and choice 3: the folder moves only while one chat has it, and a deleted chat is found out then. |
| T6 | Gap | A rename changes every path under the folder; `folder_versions` and the index are keyed by path. | Plan D16, research R14: both moved in the rename's own transaction; nothing else is keyed by a topic's path (skills and schedules aren't in topics). |
| T7 | Risk | `specs/022`'s contract and the seam's own words say the gateway reads only ids and `pinned` from Open WebUI. | Both amended (T097); ADR 0104 d12 records it. |
| T8 | Risk | The tool list has 8 bytes to spare, and the first plan added a `where` and a `topics` argument. | Plan D17: the place is in the path; no argument and no tool is added. A test holds the bound. |
| T9 | Gap | T093 as first written was a bench case, but the eval's chats have no stored chat, so no name. | Dropped from this pull request and listed as choice 11. |
| T10 | Risk | A title is a model's or a person's words reaching the agent's pre-turn text. | Only its slug does, as a folder name under the memory label; FR-071 and the constitution check. |
| T11 | Gap | Removing a topic (FR-076 as first written) had a card and a feature that no longer exist. | FR-077: not in this pull request; choice 5. |

### Constitution

Plan's check, "Topics (pull request 3b)". No principle is amended. The
one boundary that moves is what the gateway reads from Open WebUI (a
chat's title), which ADR 0104 d12 records.

### Left for the owner

The eleven choices under "Open, from pull request 3b" in plan.md.

