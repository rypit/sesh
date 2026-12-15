# Tasks: Collect a goal's likely approvals before it runs (draft)

Written once D1 to D4 are decided. For D1 A, D2 A, D4 both:

- [ ] T001 Tests first (kernel): a rule bound to a goal matches only in that goal's runs, ends with it, and never for an action that takes no rule (FR-004)
- [ ] T002 `policy.rs`: a rule's `run_source`; `make_rule` and `matches` take it
- [ ] T003 Tests first (runs): after a goal's start, one plan turn with no tools; its list is kept only where it parses, at most 10 (FR-001, FR-002)
- [ ] T004 The plan run, its words, and the list's card (FR-003)
- [ ] T005 Tests first (goal and schedule): the first run waits for the card or its expiry (FR-005)
- [ ] T006 Hostile plan text on the card in the conformance walk; `make screenshots`
- [ ] T007 ADR 0088; contracts/core.md
