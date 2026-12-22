# Tasks: A stack that follows what its agents use

**Input**: [spec.md](spec.md), [plan.md](plan.md)
**Tests**: test-first: each task's test is written and seen to fail before its code.

Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [ ] T001 ADR 0103 "The stack follows what its agents use" in `docs/decisions/`, and its README row (plan D8).

## Phase 2: Foundational (the gateway's list)

- [ ] T002 [US2] Test in `features/mod.rs`: `list_json` has `profiles` with Essential ⊂ Personal ⊂ Complete = REGISTRY ids, no test feature in any; and `reaches` names `searxng` for a feature whose outside is SearXNG, `converter` for every `shelf` feature. Then `Profile` and `Feature.profile` in `core/declare.rs`, each feature's profile (spec clarification), and `list_json` (plan D1, D2).
- [ ] T003 [US2] Test in `gateway_image.rs`: `Served::parse` reads `profiles` and `reaches`, and refuses one naming a feature not served. Then the fields; `host/fake.rs` `FAKE_FEATURES` gains both.

## Phase 3: User Story 1 - A service runs only when an agent uses it (P1)

- [ ] T004 [US1] Test in `sesh-core/src/layout.rs`: `optional_services` gives `searxng, searxng-out` for `["searxng"]`, nothing for `[]`, and every OPTIONAL service is in `services(false)`. Then `OPTIONAL` and the functions (plan D3).
- [ ] T005 [US1] Test in `up/mod.rs` (fake host): an install whose agents reach none of the three starts none of the five services, calls `remove` for each, and still starts the gateway; one with news starts `miniflux` and `feeds-out`; in both, Miniflux's database and role are still made (FR-011). Update the pinned call strings. Then `Compose::remove`, `up::needed`, `Up::services` (plan D3).
- [ ] T006 [US1] Test in `up/mod.rs`: `compose.yaml`'s gateway has no `depends_on` on an optional service. Then drop `searxng` from it (FR-005).
- [ ] T007 [US1] Test in `doctor/mod.rs`: with no agent reaching Miniflux, `services-healthy` passes without it; with one, a missing `miniflux` is reported. Then the check (plan D4).
- [ ] T008 [US1] Stack: in `tests/stack/`, the inference group (agents grant memory, library and files, not web or news) asserts `searxng`, `searxng-out`, `miniflux` and `feeds-out` don't run and `converter` does; every group's healthy-services assertion uses the install's set.

## Phase 4: User Story 2 - A person starts from a profile (P1)

- [ ] T009 [US2] Test in `agent.rs`: `--profile essential` grants exactly the fake list's Essential; `--profile personal --features news` adds news; an unknown profile fails naming the three and writes nothing. Then `--profile` in `main.rs` and `agent.rs` (plan D5).
- [ ] T010 [US2] Test in `setup.rs`: the features question lists the three profiles with what each adds, takes `personal`, and still takes a list and `all`. Then `features()` (plan D5).

## Phase 5: User Story 3 - No container's log can fill the disk (P2)

- [ ] T011 [US3] Test in `up/mod.rs`: every service in every shipped Compose file, the generated overlay and the ways-out file has the log limit. Then `x-logging` and the overlay and ways-out writers (plan D6).

## Phase 6: User Story 4 - Rotating a left-out service's secret (P3)

- [ ] T012 [US4] Test in `secret_cmd.rs`: with no agent reaching SearXNG, rotating `SEARXNG_SECRET` passes the readers check; rotating `MINIFLUX_ADMIN_PASSWORD` with no agent reaching Miniflux is refused with "no agent uses". Then plan D7.

## Phase 7: Polish

- [ ] T013 Architecture document, its diagram (`diagram.jsx` and `docs/architecture.svg` identical) and AGENTS.md (plan D8).
- [ ] T014 `make check`'s parts locally: fmt, clippy, `cargo test --workspace`; then the draft PR and CI green, every stack group.

## Dependencies

T002 → T003 → T004 → T005 → T006, T007, T008, T012. T009, T010 need T003. T011 is independent. T013 after T005. T014 last.

## Analyze (2026-12-22)

Coverage: FR-001 T002; FR-002 T002, T003; FR-003 T002; FR-004 T004,
T005, T008; FR-005 T006; FR-006 T007; FR-007 T009; FR-008 T010;
FR-009 T011; FR-010 T012; FR-011 T005; FR-012 T001, T013. Every FR
has a task; every task names its FR or story.

Found and fixed:

- **Inconsistency** (spec edge cases, T008): the inference group's
  agents grant files, which reaches the converter, so that group can't
  show "none of the five". Both now say four left out, the converter
  kept.
- **Underspecified** (FR-008, plan D5): the plan made Personal the
  setup's default; the spec now says so.
- **Coverage gap** (FR-011): no task checked Miniflux's database is
  still made when Miniflux is left out; T005 now does.

Noted, not changed:

- Setup's default was every feature but the grant features. Personal
  includes Gmail, Calendar and Contacts, which are grant features, so
  the default now grants them too; the person still connects each
  account. Listed in the PR as a choice for the owner.
- Profile membership (spec clarification) is a judgement against
  Astra's table: web and files in Personal, jobs in Personal. Listed in
  the PR as a choice for the owner.
- Constitution: no principle is touched (plan's check); no amendment.
