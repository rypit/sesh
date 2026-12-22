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
