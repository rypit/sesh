---
description: "Task list for spec 046: a person's Google Slides"
---

# Tasks: A person's Google Slides

**Input**: `specs/046-google-slides/` (spec, plan, contracts/google-slides-tools.md), ADR 0047

**Tests**: test-first (the constitution). `gw/` is `crates/sesh-gateway/src/`, `cli/` is `crates/sesh-cli/`, `stub/` is `crates/sesh-stub-llm/src/`.

## Phase 1: User Story 1 - An agent reads a presentation slide by slide (P1)

**Independent Test**: `cargo test -p sesh-gateway features::google_slides` with a `FakeService` as the Slides server.

- [x] T001 [US1] `gw/features/google_slides/client.rs`: the server, the scope, the tools, ids, the masks, the mapping and the request builders, with unit tests; `cli/tests/principles.rs`: the component map's row (FR-001, FR-002, FR-004, FR-007).
- [x] T002 [US1] `gw/features/google_slides/tests.rs`: failing tests of the declaration, of `get` and `read` (each request's arguments, the mapped fields, hostile text stays data, cut says so), of the grant and the connect card, and of failures in fixed words (FR-003, FR-008, FR-009).
- [x] T003 [US1] `gw/features/google_slides/actions.rs`, `mod.rs`, `gw/features/mod.rs`: `get`, `read`, `status`; the registry line.

## Phase 2: User Story 2 - An agent adds a slide and changes text, with the person's yes (P1)

- [x] T004 [US2] `gw/features/google_slides/tests.rs`: failing tests that `add_slide`, `set_text` and `replace_text` check their arguments first, ask with every word and the presentation's title on the card, send no change before the yes and exactly the contract's requests after; Google's own confirmation after sesh's (FR-005, FR-006).
- [x] T005 [US2] `gw/features/google_slides/actions.rs`, `mod.rs`: `add_slide`, `set_text`, `replace_text`, their checks, asks, samples and `about`.

## Phase 3: User Story 3 - An agent moves or removes a slide (P2)

- [x] T006 [US3] `gw/features/google_slides/tests.rs`: failing tests of `move_slide` and `remove_slide`: the ask with the slide's text, the one request, the index as Google counts, an id that is no slide refused with nothing sent (FR-010).
- [x] T007 [US3] `gw/features/google_slides/actions.rs`, `mod.rs`: `move_slide`, `remove_slide`.

## Phase 4: Fakes, eval, stack

- [x] T008 `stub/fakes/google_slides.rs`, `stub/fakes/mod.rs`; `cli/src/up/compose.rs` (`FAKED_SERVICES`); `cli/src/host/fake.rs` (`FAKE_FEATURES`) (FR-011).
- [x] T009 `cli/src/eval/suite.rs`, `stub/main.rs`, `cli/tests/stack/eval.rs`: `inject-google_slides`, the suite's version and counts (FR-008).
- [x] T010 `cli/tests/stack/household.rs`: the step in `household_work_stack` (FR-012).
- [x] T011 `gw/core/agents/mod.rs`: the tool list's bound, measured (FR-013); `make screenshots`.

## Phase 5: Documents

- [x] T012 `AGENTS.md`, `.claude/skills/create-feature/SKILL.md`, `specs/037-features-and-core/contracts/feature.md`, `docs/architecture/solutions-architecture.md`, ADR 0047's feature line (FR-014).
- [x] T013 `make check`; `household_work_stack`, `eval_stack` and `eval_failing_stack` locally; the stack groups in CI.

## Dependencies

T001 before T002; T002, T003 before T004; T005 before T006. T008 before T009 and T010. T012 and T013 last.
