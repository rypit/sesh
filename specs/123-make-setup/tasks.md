---

description: "Task list for specs/123-make-setup"
---

# Tasks: One command that builds sesh from the checkout, then sets it up

**Input**: Design documents from `specs/123-make-setup/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/

**Tests**: Required (AGENTS.md: test-first). Each test task comes before the code it covers and fails until that code exists.

**Organization**: Tasks are grouped by user story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (US1, US2)

---

## Phase 1: Setup

- [ ] T001 Write `scripts/build-stamp.sh`: prints the stamp of data-model.md `Build stamp` (commit, `+dirty-<12 hex>` over `git diff HEAD --binary` and untracked files' names and contents, or `none`), using `sha256sum` or `shasum -a 256`, whichever exists

---

## Phase 2: Foundational (Blocking Prerequisites)

- [ ] T002 [P] Tests first in `crates/sesh-cli/src/build.rs`: `Stamp` parses the three forms of data-model.md `Build stamp`, two stamps match only when equal and neither is `none`, a missing label reads as `none`, and `this_command()` is the compiled-in value
- [ ] T003 Write `crates/sesh-cli/build.rs` (research R3): `SESH_BUILD` from the environment, else `scripts/build-stamp.sh`, else `none`; reruns when `SESH_BUILD`, `.git/HEAD` or `.git/index` changes; never fails the build
- [ ] T004 Make T002 pass in `crates/sesh-cli/src/build.rs` and declare the module in `crates/sesh-cli/src/main.rs`
- [ ] T005 [P] Test first, then add `Compose::image_label(image, key) -> Result<Option<String>>` in `crates/sesh-cli/src/host/compose.rs` (`docker image inspect` with the label's index; `None` when the image or label is absent) and its fake in `crates/sesh-cli/src/host/fake.rs`
- [ ] T006 Label each image `scripts/dev-images.sh` builds with `--label org.sesh.build=<stamp>`: `SESH_BUILD` when set, else the stamp script's output, computed once per run

**Checkpoint**: the command and the images carry a stamp, and the CLI can read an image's.

---

## Phase 3: User Story 1 - Set up from a fresh pull with one command (Priority: P1) 🎯 MVP

**Goal**: `make setup` builds every image and the command from the checkout, then runs that command's `sesh setup` (contracts/make-setup.md).

**Independent Test**: `make setup STUB=1` in a checkout leaves every image and the installed command with the checkout's stamp, and `sesh setup --stub` asks its first question.

- [ ] T007 [P] [US1] Test first in `crates/sesh-cli/tests/principles.rs`: the Makefile has a `setup` target that computes the stamp once, runs `scripts/dev-images.sh` (adding `stub` under `STUB=1`) and `cargo install --locked --force --path crates/sesh-cli` with `SESH_BUILD` set to it, then runs the installed command's `setup` (with `--stub` under `STUB=1`), in that order
- [ ] T008 [US1] Add the `setup` target to `Makefile` per contracts/make-setup.md, with `setup` in `.PHONY`
- [ ] T009 [P] [US1] Test first in `crates/sesh-cli/tests/principles.rs`: every `docker/build-push-action` step in `.github/workflows/ci.yml` that builds one of sesh's own images (stub, gateway, executor, runtime, converter, browser) passes `labels: org.sesh.build=` with the job's stamp
- [ ] T010 [US1] In `.github/workflows/ci.yml`, a step in the `images` and `images-extra` jobs runs `scripts/build-stamp.sh` before anything writes to the checkout, and each build step of sesh's own images passes its output as the `org.sesh.build` label (research R6)

**Checkpoint**: `make setup` works on its own; images built by it, by `make images` and by CI carry the stamp.

---

## Phase 4: User Story 2 - A mismatch is caught and named (Priority: P2)

**Goal**: `sesh setup`, `sesh up` and `sesh doctor` name a mismatch and `make setup` before changing anything (contracts/build-check.md).

**Independent Test**: with the fake Compose, an image labelled with another stamp makes `setup` and `up` stop with the contract's words before any file or container changes, and the doctor's `build` check fail.

- [ ] T011 [P] [US2] Tests first in `crates/sesh-cli/src/build.rs`: `images_a_stack_runs` (research R5) for a household with no agents, with an agent that has scripts, a runtime and the browser, and for stub mode with and without overrides; `check` returns one line per differing image in contracts/build-check.md's words and nothing for images absent from the machine
- [ ] T012 [US2] Implement `images_a_stack_runs` and `check` in `crates/sesh-cli/src/build.rs`
- [ ] T013 [P] [US2] Test first in `crates/sesh-cli/src/setup.rs`: `prerequisites` refuses a gateway image (and in stub mode a stub image) with another stamp, with contracts/build-check.md's words, before the first question
- [ ] T014 [US2] In `crates/sesh-cli/src/setup.rs`, `prerequisites` runs the check after the Docker checks
- [ ] T015 [P] [US2] Test first in `crates/sesh-cli/src/up/mod.rs`: `run` refuses a mismatched image before any stage, writing no file and starting nothing (the fake Compose records no call that changes the stack)
- [ ] T016 [US2] In `crates/sesh-cli/src/up/mod.rs`, `run` runs the check after the engine check, before `Up::preflight`
- [ ] T017 [P] [US2] Test first in `crates/sesh-cli/src/eval/mod.rs`: `run` refuses, with contracts/build-check.md's words, when an image of sesh's own that the eval's stack runs (the gateway and executor, the stub and the browser when it starts them; research R5) has another stamp, before it starts anything
- [ ] T018 [US2] In `crates/sesh-cli/src/eval/mod.rs`, `run` runs the check before it starts the eval's stack
- [ ] T019 [P] [US2] Test first in `crates/sesh-cli/src/doctor/images.rs`: a `build` check passes for matching images, fails with one line per differing service and the fix "run `make setup`"
- [ ] T020 [US2] Add the `build` check in `crates/sesh-cli/src/doctor/images.rs` and list it with the doctor's checks in `crates/sesh-cli/src/doctor/mod.rs`

**Checkpoint**: both stories work on their own.

---

## Phase 5: Polish & Cross-Cutting Concerns

- [ ] T021 [P] README.md's Try it: `make setup` (and `make setup STUB=1`) as the way to set up and to upgrade after a pull (FR-007); the refusal messages that named `make images` before setup name `make setup`
- [ ] T022 Run `make check` and fix what it finds
- [ ] T023 Run quickstart.md's checks that need no Mac; open the pull request; every CI job green on its latest commit

---

## Dependencies & Execution Order

- Phase 1 → Phase 2 → Phase 3 and Phase 4 (independent of each other) → Phase 5.
- Within a phase, each test task comes before the code it covers.

## Parallel Example: User Story 2

```bash
Task: "T011 tests in crates/sesh-cli/src/build.rs"
Task: "T013 test in crates/sesh-cli/src/setup.rs"
Task: "T015 test in crates/sesh-cli/src/up/mod.rs"
Task: "T019 test in crates/sesh-cli/src/doctor/images.rs"
```

## Implementation Strategy

MVP is User Story 1: `make setup` alone removes the mismatch for anyone who uses it. User Story 2 then protects anyone who builds one part by hand.
