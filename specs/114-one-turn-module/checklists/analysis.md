# Analysis: spec 114 (spec kit's analyze step)

Run 2026-12-23 over spec.md, plan.md, tasks.md, data-model.md and the
contracts, against the constitution (4.1.0).

| Requirement | Tasks |
| --- | --- |
| FR-001 | T009, T010 |
| FR-002 | T015, T016, T025, T031 |
| FR-003 | T006, T007, T011 |
| FR-004 | T009, T011, T014 |
| FR-005 | T003, T004, T005, T016 |
| FR-006 | T010, T019, T021 |
| FR-007 | T009 (both kinds of turn: the row's feature is the run's or `chat`) |
| FR-008 | T009, T012, T013 |
| FR-009 | T027, T028 |
| FR-010 | T009 (a chat's turn dropped), T028 (the guard ends through the ending) |
| FR-011 | T015, T032, T031 |
| FR-012 | T016, T031 |
| FR-013 | T022, T024, T025 |
| FR-014 | T023, T026 |
| FR-015 | T006, T018, T029, T030 |
| FR-016 | T009, T011, T019, T032 |
| FR-017 | T031, T033 |
| FR-018 | T002, T034, T035 |
| SC-001 | T031 |
| SC-002 | T022, T023 |
| SC-003 | T022 |
| SC-004 | T019 |
| SC-005 | T027 |
| SC-006 | T018, T036, T038 |
| SC-007 | T001, T037 |

Every requirement has a task; every task maps to a requirement or a
story (T017 is wiring for FR-002; T033 follows T031).

Constrained fields: none. data-model.md adds no stored field. Its one
type with fields, `RunRequest`, is cited by T007 (`data-model.md`,
`RunRequest`); its fields carry no length, enum or null rule beyond
their Rust types.

Findings, fixed (in tasks.md, by the tasks step):

1. Inconsistency (high): T010 said a chat's turn ends through
   `Kernel::end_chat` "until T024"; the ending is T028. Corrected.
2. Coverage (medium): SC-003 (the harness is handed, letter for
   letter, the gateway lines a real chat's runtime is sent) had no
   test that compares the two. T022 now does, and also asserts the
   operator's audit row FR-013 keeps.
3. Underspecification (medium): T016 removed `run_messages` without
   saying what `/admin/test/run` hands the harness in its place. It
   hands the same body's messages; T016 says so.
4. Coverage (low): two edge cases had no named assertion: a reply that
   ends without its end marker, and a kept reply making no page for
   an address in the model's thinking. Both are in T009.

Left as they are, on purpose:

- FR-002 and FR-011/FR-012 overlap: the first says nobody else does a
  turn's steps, the others say what the chat listener and the
  scheduler keep. One is the rule, two are its two readers; T031
  checks the first and the behaviour tests the others.
- The three P1 stories are built in the order US2, US3, US1, not
  1, 2, 3: the eval's chat begins a turn, so the turn's two real users
  go first. tasks.md says so under Organization and Dependencies.
- US5 and its tasks (T029, T030) add no code: they are the proof that
  nothing a person or a runtime gets has changed, which is most of
  what this change must show.
- The spec says "the steps after a turn" and "opening lines" for the
  owner's reading; the plan and the code say after-steps, the
  after-turn hooks, the gateway's blocks. Key Entities defines the
  spec's words.
- T008 keeps `Reply { text }` and `RuntimeFailed` as the fake
  runtime's script types so that the features' tests, which another
  change is rewriting, are not edited here. They are test kit after
  this change, not the seam's types; the seam's are `Heard` and
  `Failed`.
- The reply's audit rows change their action from `relay` to `reply`
  (plan D5). No requirement names the action; the ADR (T002) records
  it and the pull request lists it for the owner.

No constitution conflict. Principle X is the one this change leans
on: tests move with the code they test, each removed test is named in
T032 with the task whose test now holds its assertion, and four new
structure checks pin what the change is for. No check is weakened, so
no amendment.

Metrics: 18 functional requirements, 7 success criteria, 38 tasks;
coverage 100%; ambiguities 0; duplications 0 (one overlap kept, above);
critical 0.
