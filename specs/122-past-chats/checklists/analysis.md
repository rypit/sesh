# Analysis: spec 122 (spec kit's analyze step)

Run on 2026-12-25 over spec.md, and again after User Story 6 (daily notes by year and month) was added at the owner's word, over spec.md, plan.md, tasks.md, research.md,
data-model.md, contracts/said.md and contracts/chats.md, against the
constitution.

| Requirement | Tasks |
| --- | --- |
| FR-001 | T006, T007, T021, T022 |
| FR-002 | T018, T019, T020, T021, T022 |
| FR-003 | T018, T021 |
| FR-004 | T004, T005, T025, T026 |
| FR-005 | T004, T025, T026 |
| FR-006 | T021, T022 |
| FR-007 | T004, T021 |
| FR-008 | T004 |
| FR-009 | T022, T023 |
| FR-010 | T012, T014 |
| FR-011 | T031, T032, T033 |
| FR-012 | T012, T014 |
| FR-013 | T013, T015 |
| FR-014 | T016, T037 |
| FR-015 | T004 (no `Said` for a background run; nothing else changes) |
| FR-016 | T009, T010, T027, T028 |
| FR-017 | T010, T027 |
| FR-018 | T029 |
| FR-019 | T027 (directory, items and row removed; `chats_kept` and `posted` hold digests only) |
| FR-020 | T010, T012, T013, T021, T027 (a negative test each) |
| FR-021 | T036 (`inject-chat`) |
| FR-022 | T017 (status), T021 (audit rows), T034 (the conformance walk: no content) |
| FR-023 | T030 |
| FR-024 | T024 |
| FR-025 | T034, T035 |
| FR-026 | T034, T035, T037, T038 |
| FR-027 | T036 |

| Success criterion | Tasks |
| --- | --- |
| SC-001 | T012, T036 |
| SC-002 | T025 |
| SC-003 | T037 |
| SC-004 | T027, T039 |
| SC-005 | T038 (measured, not gating; the owner's Mac gives the figure) |
| SC-006 | T038 (measured, not gating) |
| SC-007 | T030 |
| SC-008 | T034, T038 |

## Findings

| Id | Category | Severity | Where | Finding | Done |
| --- | --- | --- | --- | --- | --- |
| A1 | Coverage | Medium | FR-020 | no task searched as a second person for the first's chats | T012 adds the negative (tasks) |
| A2 | Coverage | Low | FR-022 | the audit rows of a kept turn and the status's counts had no test | T021 and T017 check them (tasks) |
| A3 | Inconsistency | Low | plan, tasks T026 | T026 changes the relay's cleaning; the plan's touched list did not name it | plan names `core/relay/mod.rs` |
| A4 | Underspecification | Low | contracts/said.md | a card's kind may not be readable once its address is removed | `[card shown]` with no kind (contract, data-model) |
| A5 | Measurability | Low | SC-005, SC-006 | a timing test on a shared runner would fail at random | T038 measures and prints; the owner's Mac gives the figures |
| A6 | Constitution | None | all | every principle passes; ADR 0114 is required and has its task (T002) | |
| A7 | Consistency | Low | US6, ADR 0113 | ADR 0113 d10 names `daily-notes/` with notes in it directly | ADR 0114 amends d10 (T002) |
| A8 | Coverage | Low | FR-026 | the stub's fixture and two stack tests name the flat path | T038 moves them (tasks) |

No duplication or terminology drift found: "label" in the spec is
"kind" in the code (`chat`, `chat-post`), as research R6 maps them; a
"kept chat" is the chat's directory of parts throughout.
