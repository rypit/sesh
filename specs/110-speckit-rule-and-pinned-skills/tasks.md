---

description: "Task list for spec 110"
---

# Tasks: Specs and ADRs come only from speckit, and three review skills fetched at a pin

**Input**: Design documents from `specs/110-speckit-rule-and-pinned-skills/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/ (agents-md.md, checks.md, pin.md, skills.md)

**Tests**: test-first, as the constitution asks: each check is written
and seen failing (on its planted cases, and on the repository where the
thing it checks is not there yet) before what makes it pass.

**Organization**: by user story. US1 and US2 are the owner's first ask;
US4 to US6 stand on the fetch of Phase 2.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [x] T001 `.gitignore`: `/.rust-review-results/` (the plugin's default output folder, plan D5)
- [x] T002 ADR 0106 (`docs/decisions/0106-specs-and-adrs-come-from-speckit-and-other-peoples-skills-from-a-pin.md`) and its row in `docs/decisions/README.md`: the speckit rule and its check with the starting numbers; other people's skills fetched at a pin and used under a sesh skill, not copied and not installed; the three pinned and their licences (FR-033)

## Phase 2: Foundational (the fetch; blocks US4 to US6)

- [x] T003 The self-test's cases in `scripts/pinned-skills.py selftest`, one a row of `contracts/pin.md` (the pin's refusals; fixture repositories made with git in a temp folder: only pinned paths written, a program written as a plain file, `.pin` written, an earlier folder replaced, another commit refused, a missing path refused, a link refused, a nested repository refused, nothing left after a refusal), seen failing
- [x] T004 `read_pin` (data-model.md `Pin.repository`, `Pin.commit`, `Pin.path`, each with its rule) and `fetch` in `scripts/pinned-skills.py` (plan D3) until T003 passes; `pinned-skills-check` in the `Makefile`, in `check` and `.PHONY` (FR-016, FR-019)
- [x] T005 The pins' map and its tests in `crates/sesh-cli/tests/specs.rs` (`every_pin_is_a_whole_commit_and_takes_only_its_paths`, `no_upstream_skill_is_in_the_repository`, `the_readme_credits_every_upstream`, with the planted cases of `contracts/checks.md`), failing on the repository until the pins and the credits are there (FR-019, FR-020; data-model.md "The pins' map")

## Phase 3: User Story 1 - a session is told that specs and ADRs come from speckit (P1)

**Goal**: the top of `AGENTS.md` holds the rule.

**Independent Test**: `cargo test -p sesh-cli --test specs agents_md` passes, and steps 2 and 3 read as `contracts/agents-md.md`.

- [x] T006 [US1] `agents_md_names_the_speckit_flow_in_order` in `crates/sesh-cli/tests/specs.rs` (the seven skills in order in step 2, each a folder under `.claude/skills/`, `SPECIFY_FEATURE_DIRECTORY` named; planted: one missing, two swapped), seen failing on today's `AGENTS.md`
- [x] T007 [US1] `AGENTS.md` steps 2 and 3, as `contracts/agents-md.md` has them (FR-001 to FR-007)

## Phase 4: User Story 2 - a spec or an ADR made another way fails the check (P1)

**Goal**: `make check` fails on a spec's folder without speckit's shape and on an ADR outside a spec.

**Independent Test**: `cargo test -p sesh-cli --test specs` passes on the repository and on every planted case of `contracts/checks.md`.

- [x] T008 [US2] Tests in `crates/sesh-cli/tests/specs.rs`: `the_shape_comes_from_speckits_own_files`, `a_spec_made_another_way_fails`, `an_adr_outside_a_spec_fails` (the planted cases of `contracts/checks.md`), seen failing against checks that find nothing
- [x] T009 [US2] `Shape::read`, `spec_breaks`, `adr_breaks` and the two walks (`every_spec_from_103_has_speckits_shape`, `every_adr_from_0100_belongs_to_a_spec`) in `crates/sesh-cli/tests/specs.rs` (plan D2; FR-009 to FR-014); the hard rule that points to them in `AGENTS.md`

## Phase 5: User Story 3 - "done" comes with the check's result (P2)

**Goal**: one hard rule.

**Independent Test**: the hard rules of `AGENTS.md` hold the item of `contracts/agents-md.md`. (Words a session follows; no check can see a session's report, so there is no test.)

- [x] T010 [US3] The hard rule in `AGENTS.md`: run the check that proves it, show its result, or say it couldn't be run and name the CI job (FR-008)

## Phase 6: User Story 4 - the architecture review skill (P2)

**Goal**: `architecture-review`, on Matt Pocock's four skills at a pin.

**Independent Test**: `python3 -I scripts/pinned-skills.py fetch architecture-review` prints its folder with the four skills and the licence; the map's test passes for its row; `git status` is clean.

- [x] T011 [US4] `.claude/skills/architecture-review/pin` (`mattpocock/skills` at 688f28b1fffc493a91d0d92f4a41ec1a8a853194, the five paths of data-model.md) and `.claude/skills/architecture-review/SKILL.md` as `contracts/skills.md` outlines it (FR-021 to FR-026, FR-017)

## Phase 7: User Story 5 - the Rust rules skill (P2)

**Goal**: `rust-rules`, on `leonardomso/rust-skills` at a pin.

**Independent Test**: the fetch prints its folder with `SKILL.md`, `rules/` (268 files), `references/` and the licence, and no `checks/`.

- [x] T012 [US5] `.claude/skills/rust-rules/pin` (`leonardomso/rust-skills` at 0e94a9e517cb2539bfd30694f5d785f610c27374, four paths) and `.claude/skills/rust-rules/SKILL.md` (FR-027 to FR-029, FR-017)

## Phase 8: User Story 6 - Trail of Bits' rust-review from a pin (P3)

**Goal**: `rust-security-review` says how the plugin is run, unmodified, and the README credits all three.

**Independent Test**: the fetch prints its folder with `plugins/rust-review` (86 files) and `LICENSE`, each byte the pinned commit's; the README test passes.

- [x] T013 [US6] `.claude/skills/rust-security-review/pin` (`trailofbits/skills` at c8b882174a4a67ef0ff56ea9eb1f02fd62e764e5, two paths) and `.claude/skills/rust-security-review/SKILL.md` (FR-030 to FR-032, FR-017). Nothing of the plugin is run and `uv` is not installed by this task
- [x] T014 [US6] The credits in `README.md`, Development, as `contracts/agents-md.md` has them (FR-020)

## Phase 9: Polish

- [x] T015 `AGENTS.md`: the hard rule on other people's skills, the fetch in the developer's commands, "the pinned-skills check" in `make check`'s line (FR-018)
- [x] T016 `quickstart.md` steps 1 to 5: `cargo test -p sesh-cli --test specs`, the self-test, the three fetches with `git status` clean after (SC-005, SC-008), `make check`, the three `SKILL.md` files read against `contracts/skills.md`; and SC-004: the shape check's headings looked for in specs 108 (on `feature/folder-store`) and 109 (on its branch), read with `git show`
- [x] T017 `cargo fmt --all --check` and `cargo clippy --locked --workspace --all-targets -- -D warnings` clean on `crates/sesh-cli/tests/specs.rs`

## Dependencies & Execution Order

- Phase 1 first; T002 (the ADR) before the checks that read it (T009's ADR walk reads `docs/decisions/` and this spec's plan and tasks).
- Phase 2 blocks Phases 6 to 8: the skills' first step is the fetch, and T005's tests are what their pins must pass.
- US1 (T006, T007) and US2 (T008, T009) need nothing from Phase 2 and are the smallest change that answers the owner's first ask.
- US3 (T010) is one line; after T007, in the same file.
- US4, US5, US6 are independent of each other; T014 needs all three rows' pins only for the README's wording.
- T015 after T007, T009 and T010 (same file, `AGENTS.md`).

## Parallel Example

Nothing here is worth running in parallel: the tasks share three files
(`AGENTS.md`, `specs.rs`, `pinned-skills.py`).

## Implementation Strategy

1. Phases 1, 3 and 4: the rule and its check. That alone is what the
   owner asked for first, and could merge alone.
2. Phase 2, then one skill at a time (Phases 6, 7, 8), each checked by
   its fetch.
3. Polish, `make check`, the pull request as a draft with the choices
   for the owner.

## Notes

- A task is ticked here as it is done, by `/speckit-implement`.
- ADR 0106 is written in T002 and nowhere else.
- `rust-review` is fetched in T016 to prove the pin; it is never run.
- T016, 2026-12-23: every target of `make check` ran and passed in the
  session but `cargo deny check` (cargo-deny is not installed there);
  CI's `make check` step runs it. This change adds no dependency.
