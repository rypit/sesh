# Analysis: spec 123 (spec kit's analyze step)

Run on 2026-12-27 over spec.md, plan.md, tasks.md, research.md,
data-model.md, contracts/app-api.md, contracts/card-messages.md,
contracts/cli.md and quickstart.md, against the constitution (4.1.0).

## Coverage

| Requirement | Tasks |
| --- | --- |
| FR-001 | T003, T005, T006, T008 |
| FR-002 | T024, T053 |
| FR-003 | T053, T056 |
| FR-004 | T053 |
| FR-005 | T024, T053 |
| FR-006 | T005 (CSP), T022 (no image, no markup) |
| FR-007 | T015, T016 |
| FR-008 | T015, T016, T017, T018 |
| FR-009 | T015 |
| FR-010 | T015 |
| FR-011 | T026, T027, T028 |
| FR-012 | T026, T029 |
| FR-013 | T015, T016, T055 |
| FR-014 | T055 |
| FR-015 | T011 |
| FR-016 | T011, T040, T057 |
| FR-017 | T019, T025, T044, T047 (a negative test each) |
| FR-018 | T013, T020 |
| FR-019 | T020, T024 |
| FR-020 | T049 |
| FR-020a | T036 |
| FR-021 | T023, T050 |
| FR-022 | T049 |
| FR-023 | T012, T034, T035 |
| FR-024 | T034 |
| FR-025 | T044, T046 |
| FR-026 | T024, T032 |
| FR-027 | T030, T031, T033 |
| FR-028 | T030 |
| FR-029 | T043 |
| FR-030 | T045 |
| FR-031 | T047, T048 |
| FR-032 | T047, T048 |
| FR-033 | T051, T052 (and contracts/app-api.md: every time RFC 3339 UTC) |
| FR-034 | T051, T052 |
| FR-035 | T052 |
| FR-036 | none: out of scope, spec 124 |
| FR-037 | T007, T008, T037, T038, T039 |
| FR-038 | T008 |
| FR-039 | T009, T028 |
| FR-040 | T040 |
| FR-041 | T025, T037, T041, T042 |
| FR-042 | T002, T057 |

| Success criterion | How checked |
| --- | --- |
| SC-001 | quickstart step 2 (T059) |
| SC-002 | T030 |
| SC-003 | quickstart step 3 on the reference Mac (no automated timing; stack timing is not representative) |
| SC-004 | T054 (screenshots of every screen, both sizes, both themes) |
| SC-005 | T007, T008 |
| SC-006 | T019, T025 |
| SC-007 | T051, T052 |

## Findings

| ID | Category | Severity | Where | Finding | Resolution |
| --- | --- | --- | --- | --- | --- |
| A1 | Coverage | Medium | FR-013, T015 | Ending sign-ins when the operator removes a user had no test | Added to T015 |
| A2 | Coverage | Medium | Edge Cases, T052 | "A browser that gives no time zone" had no task | Added to T052 |
| A3 | Coverage | Medium | Edge Cases, T024 | Reloading a chat after a dropped stream, and the sign-in page for every screen with no sign-in, had no page task | Added to T024 |
| A4 | Constitution | Medium | IV, Languages | IV names Open WebUI's header; the Languages constraint doesn't name a page script in the person's browser | T004 amends both (4.2.0), ADR 0117 records why |
| A5 | Constitution | Low | VIII | Replacing an adopted component with built code | Justified in plan.md Complexity Tracking (the owner's decision) |
| A6 | Dependency | Low | research R3, T018 | `webauthn-rs` links OpenSSL; `cargo deny` or the image may refuse it | T018 checks first and falls back to `webauthn-rp`; the contract is the same |
| A7 | Ordering | Low | spec 121 | Spec 121 (unmerged) changes how a long chat's history is cut | research R5: whichever lands second takes the other's rule into the turn's input |
| A8 | Measurability | Low | SC-003 | One second to the first words can't be timed on CI's stub | Checked by hand on the reference Mac (quickstart step 3) |

No critical or high finding. No requirement without a task but FR-036,
which is out of scope by the owner's choice. No task without a
requirement but T001, T002, T004 and T058 (setup, ADR, constitution,
security review).
