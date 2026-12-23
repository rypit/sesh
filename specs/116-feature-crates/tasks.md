---

description: "Task list for features out of the gateway"
---

# Tasks: Features out of the gateway: the core, each feature and the list of features are crates of their own

**Input**: Design documents from `specs/116-feature-crates/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: asked for by the spec (FR-010, FR-013, FR-024) and by the
constitution's workflow: each test task comes before the change it
checks and is seen failing first. No existing test is dropped or
weakened (FR-016).

**Organization**: by user story. The stories are faces of one move, so
they share a foundation (the baseline, the layout checks, the move
itself). The two P1 stories come first: the build refuses a feature
that names another (US1) and nothing changes for an install (US2);
then the core's tests and the test kit (US3), the paths and documents
(US4) and the rebuild (US5).

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: the user story the task belongs to
- Paths are from the repository's root. After T007, `core/` is
  `crates/sesh-gateway-core/src/` and `features/<id>/` is
  `crates/features/<id>/src/` (contracts/short-names.md)

## Phase 1: Setup

**Purpose**: what main does, kept to compare against

- [X] T001 Record the baseline from main at ef9168b under `target/116/` as quickstart.md says: `features.main.json`, `schema.main.json`, `schema-tests.main.json`, `list.main.txt` (every test's name by crate), and the count of `.rs` files the principle checks read from `crates/sesh-gateway/src`
- [X] T002 Put the move's script where other branches can use it, `/mnt/project-files/crate-move/crate_move.py` (research R2; outside the repository), with its rewrite-only mode, and note in it the commit it was written against

---

## Phase 2: Foundational (the layout checks, then the move)

**Purpose**: the checks that hold the layout, seen failing; then the
move that makes them pass. Every story needs both.

**⚠️ CRITICAL**: no story's work can begin until the move is in

### Tests first

- [X] T003 Write `a_feature_is_built_from_the_core_alone` and `the_core_is_built_from_no_feature` in `crates/sesh-cli/tests/principles.rs`, each over manifests read as TOML with a planted case that fails (contracts/layout.md); see both fail on main's layout (no `crates/features`)
- [X] T004 Write `the_test_kit_is_switched_on_only_for_tests` in `crates/sesh-cli/tests/principles.rs` with planted cases (a `testing` in `[dependencies]`, a default, a feature crate whose `testing` does not pass the core's on, the list's crate missing one) (contracts/layout.md, contracts/test-kit.md); see it fail
- [X] T005 Write `the_folders_the_workspace_and_the_list_name_the_same_features` in `crates/sesh-cli/tests/principles.rs` with planted cases (a folder not listed, a line with no folder, a package not named for its folder, a `lib.rs` without `#![forbid(unsafe_code)]`) (contracts/layout.md); see it fail
- [X] T006 Write `the_checks_read_every_file_of_the_gateway` in `crates/sesh-cli/tests/principles.rs` (contracts/short-names.md): the readers return files from the core, every feature's folder, the list's crate and the program, and skip no `.rs` file but test code; see it fail

### The move

- [ ] T007 Run the script on the branch (research R2): the `git mv`s of `crates/sesh-gateway/src/core`, each `crates/sesh-gateway/src/features/<id>`, `src/features/mod.rs`, the assets, `examples/card-gallery.rs` and `tests/browser_chrome.rs` to their new places, and the path rewrites in the moved Rust files; then `cargo fmt --all`
- [ ] T008 Write the manifests: the root `Cargo.toml` (members `crates/features/*`, `crates/sesh-features`, `crates/sesh-gateway-core`; one `[workspace.dependencies]` line for each new crate), `crates/sesh-gateway-core/Cargo.toml` (with `[features] testing = []`), each `crates/features/<id>/Cargo.toml` (contracts/feature-crate.md), `crates/sesh-features/Cargo.toml`, `crates/sesh-gateway/Cargo.toml` (data-model.md "The crates"); update `Cargo.lock` for the new members only
- [ ] T009 Make the program build: `crates/sesh-gateway/src/lib.rs` names only `forward` and `proxy`; `main.rs` and `proxy.rs` name `sesh_gateway_core::…` and `sesh_features`; `#![forbid(unsafe_code)]` opens `crates/sesh-gateway-core/src/lib.rs`, `crates/sesh-features/src/lib.rs` and each `crates/features/<id>/src/lib.rs`; the paths of files built in (`core/cards/map.rs`, `core/cards/model/icon.rs`, `features/files/make/font.rs`) follow the assets; `cargo build --locked --workspace` passes
- [ ] T010 Prune each new manifest to what its crate's code names, with `RUSTFLAGS=-Wunused_crate_dependencies cargo check --workspace` read once (research R6); what only a crate's tests name goes under `[dev-dependencies]`

**Checkpoint**: the programs build from the new crates; T003 and T005 pass; the tests do not build yet

---

## Phase 3: User Story 1 - A feature that names another does not build (Priority: P1) 🎯 MVP

**Goal**: the compiler, and a check of the manifests, keep a feature to the core

**Independent Test**: a line in one feature that uses another fails that feature's build; the manifest checks pass

- [ ] T011 [US1] Make `crates/sesh-cli/tests/principles.rs`' readers (`sources`, `sources_to_tests`) gather the four places under today's short names (contracts/short-names.md); change the rows that name a moved root's `mod.rs` to `lib.rs` and the messages' "in sesh-gateway/src/"; T006 passes and every existing principle check passes with its planted case still failing; the number of files the readers return is T001's count less only the test modules that moved out of the core, checked by hand
- [ ] T012 [US1] Try the story's test by hand and keep the compiler's message for the pull request: `use sesh_feature_memory::MEMORY;` in `crates/features/web/src/actions.rs` fails `cargo check -p sesh-feature-web`; take it out (quickstart.md, SC-001)
- [ ] T013 [US1] See T003's two checks pass on the real manifests and that `the_core_names_no_feature_and_a_feature_names_no_other` still reads the core and every feature (its count of features is main's twenty)

**Checkpoint**: story 1 holds for code; tests come with story 3

---

## Phase 4: User Story 2 - Nothing changes for an install (Priority: P1)

**Goal**: the same program, the same output, the same images

**Independent Test**: the three `diff`s of quickstart.md print nothing; the images build

- [ ] T014 [US2] Compare `sesh-gateway features`, `sesh-gateway schema` and the schema with the test features against T001's files: 0 bytes differ (FR-017, SC-002)
- [ ] T015 [US2] Give the image's build every member's manifest: a manifests stage and placeholders beside every `Cargo.toml` in `deploy/sesh.Dockerfile` (research R9), the cargo command unchanged so `scripts/ci-binaries.sh` still reads it; `make images IMAGES="gateway stub"` builds and `docker run --rm sesh-gateway:dev features` prints T001's `features.main.json`
- [ ] T016 [US2] Check the move was a move where the runs group works: `git diff -M main -- crates/sesh-gateway-core/src/runs crates/sesh-gateway-core/src/relay crates/sesh-gateway-core/src/agents` shows only renamed files whose changed lines are rewritten paths, reformatted imports and (from story 3) tests taken out (FR-020); record the summary for the pull request

**Checkpoint**: a gateway built from the branch is main's gateway

---

## Phase 5: User Story 3 - The core names no feature, in its tests too (Priority: P2)

**Goal**: the core's tests pass alone; the tests over every feature run in the list's crate; the test kit is behind a switch

**Independent Test**: `cargo test -p sesh-gateway-core` with no feature built; `cargo test -p sesh-features`; `make no-test-kit-in-the-program`

### The test kit's switch

- [ ] T017 [US3] Put `core/testing/` behind `#[cfg(any(test, feature = "testing"))]` in `crates/sesh-gateway-core/src/lib.rs` and make the kit's `pub(crate)` items `pub`; gate the test-only items research R3 lists (`core/declare.rs`, `core/credentials.rs`, `core/cards/model/mod.rs`, `core/cards/model/render.rs`, `core/cards/mod.rs`, `core/runs/scheduler.rs`, `core/seams/webui.rs`, `core/data.rs`, `core/sessions.rs`) the same way; fix the two `include_str!` paths that are one folder shallower (`core/cards/model/mod.rs`, `core/testing/mod.rs`); `cargo check -p sesh-gateway-core --features testing` passes without warnings
- [ ] T018 [US3] Move each feature's conformance seed out of its `tests.rs` into `crates/features/<id>/src/seed.rs` behind `#[cfg(any(test, feature = "testing"))]`, and set `seed` under the same condition in its `lib.rs` (contracts/feature-crate.md): browser, files, google_calendar, google_contacts, google_docs, google_mail, google_sheets, google_slides, job, memory, schedule

### The tests that name real features

- [ ] T019 [US3] Create `crates/sesh-features/src/together/mod.rs` (`#[cfg(test)] mod together;` in `lib.rs`) and move `every_registered_feature_conforms` from `core/testing/conformance.rs` to `together/conforms.rs`, with an assertion that the eleven features of T018 have a seed in this build (research R5)
- [ ] T020 [P] [US3] Move `every_schema_part_can_be_recorded` (`core/testing/mod.rs`), `every_agent_column_of_the_core_and_the_features_is_a_uuid` (`core/data.rs`) and the real-registry half of the schema test in `core/declare.rs` to `crates/sesh-features/src/together/tables.rs`; the half on a made-up feature stays in `core/declare.rs` (research R4)
- [ ] T021 [P] [US3] Move the assertion that no feature takes the core's command id from `core/commands.rs` to a test of its own in `crates/sesh-features/src/together/commands.rs`
- [ ] T022 [US3] Move the seven gallery tests and `a_grant_opens_only_so_many_cards_and_each_says_which_grant_opened_it` from `core/cards/tests.rs`, and `every_card_fits_one_phone_screen` from `core/cards/model/mod.rs`, to `crates/sesh-features/src/together/cards.rs`; offer what they call in the core behind `testing` at its own place, nothing wider (contracts/test-kit.md)
- [ ] T023 [P] [US3] Move the list card's tests that use `GOOGLE_CONTACTS` from `core/cards/list.rs` to `crates/sesh-features/src/together/lists.rs`; a test there that uses only the test feature stays
- [ ] T024 [P] [US3] Move the four tests of the tool list over `REGISTRY` from `core/agents/tests.rs` to `crates/sesh-features/src/together/tools.rs`
- [ ] T025 [US3] `cargo test -p sesh-gateway-core` passes with no `sesh-feature-…` crate built (read cargo's "Compiling" lines); `rg -n "sesh_feature_|sesh_features|crate::features" crates/sesh-gateway-core` finds nothing

### The features' own tests and what else is built for tests

- [ ] T026 [US3] Make each feature's tests build and pass in its crate: the dev-dependencies of `crates/features/library` (memory), `crates/features/files` (library) and `crates/features/schedule` (job); whatever else of the core a feature's tests call that the trial found private, offered behind `testing`; `cargo test -p sesh-feature-<id>` for all twenty
- [ ] T027 [P] [US3] Move the browser's Chrome test's paths: `crates/features/browser/tests/browser_chrome.rs` names `sesh_gateway_core` and `sesh_feature_browser`, its dev-dependencies are in `crates/features/browser/Cargo.toml`; `crates/sesh-cli/tests/stack/main.rs` and `stack/browser.rs` name its new path and package (FR-022); `cargo test -p sesh-feature-browser --test browser_chrome --no-run` builds
- [ ] T028 [P] [US3] Point the CLI's tests at the new crates: `crates/sesh-cli/Cargo.toml` dev-dependencies (`sesh-features`, `sesh-gateway-core`, `sesh-gateway`), `crates/sesh-cli/src/eval/suite.rs`; and the gallery's example `crates/sesh-features/examples/card-gallery.rs` with its font from `crates/features/files/assets/`
- [ ] T029 [US3] Add the guard `no-test-kit-in-the-program` to `Makefile` and to `check` (contracts/layout.md); T004's check passes on the real manifests; see the guard fail with `testing` planted in `crates/sesh-gateway/Cargo.toml`'s `[dependencies]`, then take it out

**Checkpoint**: `cargo test --locked --workspace` passes; the test count matches T001's list (T037 writes it up)

---

## Phase 6: User Story 4 - Adding or removing a feature is its folder and a few lines (Priority: P2)

**Goal**: everything that named the old place names the new one, and the documents say how a feature is added and removed

**Independent Test**: quickstart.md's search finds nothing; the skill's steps name places that exist

- [ ] T030 [P] [US4] `Makefile`: `screenshots` runs `-p sesh-features --example card-gallery`; `.github/workflows/ci.yml`: the cards' path filter names the new places and the Chrome test builds `-p sesh-feature-browser`; check `.github/workflows/badges.yml` needs nothing (research R7)
- [ ] T031 [P] [US4] `scripts/vendor-maplibre.sh` and `scripts/subset-icons.py` write to `crates/sesh-gateway-core/assets/`; `scripts/vulnhunter.py`'s sample paths and `.github/vulnhunter/scan.md`'s account of what is test code name the new places; `NOTICE` names the new paths of the link-cleaning rules and the fonts; `make vulnhunter-check` passes
- [ ] T032 [US4] Write ADR 0110, `docs/decisions/0110-the-gateways-core-each-feature-and-the-list-are-crates.md`, naming specs/116, amending ADR 0043 d1; add it to `docs/decisions/README.md` and an "Amended by" line to `docs/decisions/0043-features-and-a-core.md` (FR-026)
- [ ] T033 [US4] `AGENTS.md`: the map's rows for the core, the features and the list's crate, with the short names said once; "Features" and the hard rules where they say how a feature is listed, added and removed and where the conformance walk and the test kit are; the commands (`cargo test -p …`, the screenshots); `README.md`'s link to the features (FR-023, FR-025)
- [ ] T034 [P] [US4] `.claude/skills/create-feature/SKILL.md` says where a feature's crate goes and its four lines (contracts/feature-crate.md); `.claude/skills/architecture-review/SKILL.md`'s example path; `docs/architecture/solutions-architecture.md` where it names the core's and the features' place (the diagram does not change: research R7)
- [ ] T035 [US4] Search for what still names the old place (quickstart.md, story 4) and fix what a build, a check, a script or a reader follows, comments in moved code that give a full path included; past specs, ADRs before 0110 and `docs/research/` stay (SC-007)

**Checkpoint**: nothing current points at `crates/sesh-gateway/src/core` or `…/features`

---

## Phase 7: User Story 5 - A change to one feature builds that feature again, not all of them (Priority: P3)

**Goal**: shown once, not engineered

**Independent Test**: quickstart.md, story 5

- [ ] T036 [US5] After a full build, touch `crates/features/weather/src/lib.rs`, build again and keep cargo's "Compiling" lines for the pull request: `sesh-feature-weather`, `sesh-features`, `sesh-gateway` and none of the core or another feature; `cargo test -p sesh-feature-weather` runs only its tests (SC-005)

---

## Phase 8: Polish & Cross-Cutting Concerns

- [ ] T037 Compare every test's name by crate with T001's list (research R8): none dropped, none newly ignored; write the counts by crate, before and after, for the pull request (FR-016, SC-004)
- [ ] T038 List every item of the core whose visibility or `cfg` condition differs from main (`git diff -M main -- crates/sesh-gateway-core | grep -E '^[-+].*(pub|cfg\()'`), each with the test in another crate that uses it; none is public in an ordinary build that was not public on main (FR-011, contracts/test-kit.md); the list goes in the pull request
- [ ] T039 `make check` passes here (fmt, clippy with `-D warnings`, every test, npm, vulnhunter, pinned skills, diagram, compose, the guards; cargo-deny in CI if it is not installed here)
- [ ] T040 `make screenshots-check`: no picture differs (FR-019, SC-003)
- [ ] T041 Hand the script and a note on merging to the runs group's thread (research R10); open the draft pull request with "Choices for the owner" (the five clarifications, the seed's switch, the image's manifests stage, each with its alternatives), the evidence of T012, T014, T016, T036, T037 and T038, and what the folder store's branch, PR 226 and PR 266 do when they are next brought up to main
- [ ] T042 Every check on the pull request's last commit passes in CI, each stack group and the card pictures included; a failure's cause is found, not only re-run (SC-008)

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: none; T001 must be read from main before T007
- **Foundational (Phase 2)**: T003 to T006 before T007 (seen failing first); T007 → T008 → T009 → T010
- **US1 (Phase 3)**: after Phase 2
- **US2 (Phase 4)**: after Phase 2; T016 is read again after US3
- **US3 (Phase 5)**: after Phase 2; T017 before T018 to T028; T019 before T020 to T024 (it creates the module); T025 after T019 to T024
- **US4 (Phase 6)**: after US3 (the documents describe what is there)
- **US5 (Phase 7)**: after US3
- **Polish (Phase 8)**: after all stories

### User Story Dependencies

- **US1** and **US2** need only the move.
- **US3** needs the move; it is where the tests build again, so `make check` first passes after it.
- **US4** describes US1 to US3.
- **US5** is read off the finished layout.

### Parallel Opportunities

- T020, T021, T023 and T024 move tests out of different core files into different files of `together/`.
- T027 and T028 touch different crates.
- T030, T031 and T034 touch different files.

## Parallel Example: User Story 3

```bash
# After T019 has made together/:
Task: "T020 tables.rs from core/testing/mod.rs, core/data.rs, core/declare.rs"
Task: "T021 commands.rs from core/commands.rs"
Task: "T023 lists.rs from core/cards/list.rs"
Task: "T024 tools.rs from core/agents/tests.rs"
```

## Implementation Strategy

### MVP First

Phases 1 to 3: the move, with the build refusing a feature that names
another. It is not mergeable alone (the tests do not build until US3),
so it is a checkpoint, not a release.

### Incremental Delivery

One pull request, in commits a reader can follow: the spec; the layout
checks, failing; the move as renames and rewritten paths; the test
kit's switch, the seeds and the moved tests; the build files, scripts
and documents with the ADR.

## Notes

- A task that moves a test keeps the test's name and body; where a
  test is split in two (T020, T021) both halves keep what they
  asserted.
- No expected value in any existing test changes. If one must, the
  task stops and the reason goes in the pull request.
- Commit after each phase; never leave `make check` red at the end of
  the work.
