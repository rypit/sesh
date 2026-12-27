# Feature Specification: One command that builds sesh from the checkout, then sets it up

**Feature Branch**: `claude/make-setup-rebuilds`

**Created**: 2026-12-27

**Status**: Draft

**Input**: The owner, 2026-12-26, after a fresh setup on his Mac from
main: "crate scheme mismatches decayed I didn't rebuild crates first",
and then: "I'd like a make setup that rebuilds the crates".

What happens today, on main at 3295bd6 (read from the code,
2026-12-27):

- The `sesh` command and sesh's images are built by two separate
  commands: `cargo install --path crates/sesh-cli` and `make images`.
  The README's Try it runs them one after the other, then `sesh
  setup`.
- `sesh setup` and `sesh up` read the gateway's schema steps and the
  features it serves from the gateway image on this machine
  (`sesh-gateway:dev`), whatever commit it was built from. Nothing
  records which commit an image or the command came from, and nothing
  compares them.
- So after a pull, a command built from the new commit can meet
  images from an older one, or the other way round. Setup then stops
  on a schema or feature mismatch whose message names neither cause
  nor fix, or, worse, sets up a stack whose parts disagree.

## Clarifications

### Session 2026-12-27

- Q: Should this spec also fix the 10-minute wait before `sesh up` links a new Open WebUI account? → A: No; the owner said "We're going to scrap open webui", so no Open WebUI work goes in this spec.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Set up from a fresh pull with one command (Priority: P1)

The operator pulls sesh and runs one command in the checkout. It
builds every image sesh runs and the `sesh` command from that
checkout, then starts the guided setup, which carries on as it does
today.

**Why this priority**: It is what the owner asked for, and it removes
the mismatch at its source: everything the setup uses comes from the
same checkout.

**Independent Test**: In a checkout whose images and command are
older than it, run the command: afterwards every image sesh names and
the installed `sesh` report the checkout's commit, and the guided
setup has started.

**Acceptance Scenarios**:

1. **Given** a checkout at a newer commit than the images and the
   installed command, **When** the operator runs `make setup`,
   **Then** the images and the command are rebuilt from the checkout
   before the setup asks its first question.
2. **Given** an install that exists, **When** the operator runs `make
   setup` again after a pull, **Then** the setup keeps what is there
   and carries on, as `sesh setup` does today.
3. **Given** a build that fails (an image or the command), **When**
   the operator runs `make setup`, **Then** it stops before the setup
   starts, and says which build failed.
4. **Given** the operator wants to try sesh with no model, **When** they
   run the command in stub mode, **Then** it builds what stub mode needs
   and starts the setup in stub mode.

---

### User Story 2 - A mismatch is caught and named (Priority: P2)

When the images and the `sesh` command come from different commits,
because one was rebuilt without the other, `sesh setup` and `sesh up`
stop before they change anything, and say that the two differ and that
`make setup` rebuilds both. `sesh doctor` reports the same.

**Why this priority**: It protects anyone who builds one part by hand,
or who pulls and runs `sesh up` without rebuilding.

**Independent Test**: Build the command from one commit and the
images from another; `sesh setup`, `sesh up` and `sesh doctor` each
name both commits and the fix, and nothing in the stack or the data
folder has changed.

**Acceptance Scenarios**:

1. **Given** images from one commit and the command from another,
   **When** the operator runs `sesh setup` or `sesh up`, **Then** it
   stops before writing anything, naming both commits and `make setup`.
2. **Given** the same, **When** the operator runs `sesh doctor`,
   **Then** one check fails with the same words.
3. **Given** images and command from the same commit, **When** the
   operator runs any of the three, **Then** no check about it shows
   beyond a pass in the doctor.

---

### Edge Cases

- A checkout with uncommitted changes: the build says so, and two
  builds of the same commit with different changes are not taken as a
  match.
- An image or a command built before this change, which records no
  commit: treated as a mismatch, with the same fix.
- Stub mode and the eval's own images, which the tests build: held to
  the same rule wherever sesh's own images run.
- Images named by an override in stub mode (ADR 0071): the rule
  applies to the image the override names.
- A checkout that isn't a git repository (a downloaded archive): the
  build still runs and records that it has no commit.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The repository MUST offer `make setup`, which builds every
  one of sesh's own images and installs the `sesh` command from the
  checkout, then runs `sesh setup`.
- **FR-002**: `make setup` MUST stop before `sesh setup` when any build
  fails, saying which.
- **FR-003**: `make setup` MUST take stub mode, building what stub mode
  needs and passing it to `sesh setup`.
- **FR-004**: Every image sesh builds and the `sesh` command MUST
  record the commit of the checkout they were built from, marked when
  the checkout had uncommitted changes.
- **FR-005**: `sesh setup` and `sesh up` MUST refuse, before changing
  anything, when an image of sesh's own that the stack runs records
  another commit than the command, or none, naming both and `make
  setup`.
- **FR-006**: `sesh doctor` MUST report the same mismatch as a failed
  check, with the same fix.
- **FR-007**: The README's Try it and the operator's documents MUST
  name `make setup` as the way to set up and to upgrade after a pull.

### Key Entities

- **Build commit**: the commit a build came from, with a mark when the
  checkout had uncommitted changes, or a word saying there was none.
  Each of sesh's images and the `sesh` command carries one.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a pull, one command takes a Mac from an older
  install to a running setup, with no other build step typed.
- **SC-002**: In every combination of command and images from two
  commits, `sesh setup`, `sesh up` and `sesh doctor` name the
  mismatch and its fix, and none of them changes the stack or the data
  folder first.
- **SC-003**: A setup with matching builds asks nothing more and takes
  no longer than today's, beyond the build itself.

## Assumptions

- The operator has the tools the README already asks for (Docker,
  Rust); `make setup` installs no tool.
- A build reuses what Docker and Cargo cached, so an upgrade rebuilds
  only what changed.
- Outside images sesh pulls by digest (Postgres, Open WebUI and the
  rest) are pinned already and are not part of the check.
- Docker's address pools, which the owner met in the same run, are
  their own change. Nothing here is specific to Open WebUI, which the
  owner plans to replace.
