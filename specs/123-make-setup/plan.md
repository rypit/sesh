# Implementation Plan: One command that builds sesh from the checkout, then sets it up

**Branch**: `claude/make-setup-rebuilds` | **Date**: 2026-12-27 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/123-make-setup/spec.md`, with the owner's answer of 2026-12-27 (its Clarifications)

## Summary

The `sesh` command and sesh's images are built by two commands, and
nothing ties them together, so after a pull `sesh setup` can read a
schema and a feature list from an image built from another commit
(research R1). This plan:

- adds one stamp for a build, written by one script,
  `scripts/build-stamp.sh`: the checkout's commit, and when the
  checkout has uncommitted changes, `+dirty-` and a hash of them
  (research R2; data-model.md);
- stamps the `sesh` command at compile time (a build script in
  `crates/sesh-cli` that reads `SESH_BUILD`, else runs the stamp
  script) and every image `scripts/dev-images.sh` builds (a Docker
  label, `org.sesh.build`), and the images CI builds with the same
  label (research R3, R4);
- adds `make setup` (and `make setup STUB=1`): one stamp, every image,
  the command installed with `cargo install --locked --force`, then
  that command's `sesh setup` (contracts/make-setup.md);
- checks the stamps before anything changes: `sesh setup` checks the
  gateway image (and the stub's in stub mode) before its first
  question, `sesh up` checks every one of sesh's own images the stack
  will run before its first stage, and `sesh doctor` gains a `build`
  check over the running services (contracts/build-check.md);
- names `make setup` in the README's Try it and in the refusals.

Tests come first: the stamp's parsing and comparison, the images a
stack runs, the refusal's words and that nothing is written before it
(fake Compose), the doctor check, the Makefile target's shape
(`principles.rs`), and the CI label (a test that reads `ci.yml`).

## Technical Context

**Language/Version**: Rust 1.97 (workspace toolchain); POSIX shell for
the stamp script, the image script and the Makefile.

**Primary Dependencies**: none new. Git and Docker, which the README
already asks for; `sha256sum` or `shasum` for the dirty hash.

**Storage**: none. The stamp lives in the binary (a compile-time
environment value) and in each image's labels.

**Testing**: `cargo test -p sesh-cli` (unit tests with the fake
Compose in `host/fake.rs`; `tests/principles.rs` for the Makefile and
CI shape); the stack tests in CI exercise the check end to end, since
every stack test runs `sesh up` against labelled images.

**Target Platform**: macOS (Docker Desktop or OrbStack) and Linux, as
today.

**Project Type**: CLI and build scripts.

**Performance Goals**: the check adds one `docker image inspect` per
image (at most six) to `sesh setup`, `sesh up` and `sesh doctor`.

**Constraints**: refuse before any file, network or container changes
(FR-005); a build with no git or no stamp script still builds, stamped
`none` (spec edge case).

**Scale/Scope**: six images (gateway, executor, runtime, converter,
browser, and stub in stub mode); one new CLI module; one new doctor
check.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

- **I-VI (trust, ways out, secrets, isolation, approvals, agent
  content)**: untouched. The stamp is a commit and a hash, never a
  secret; no service gains a network, a route or a credential.
- **VII Local-first**: untouched; nothing reaches outside.
- **VIII Adopt before build / one module per component**: Docker stays
  reached only through `host/compose.rs` (a new trait method,
  `image_label`). Git is reached only by the build script and the stamp
  script at build time, never by the running CLI; no component map
  entry changes.
- **X Every guarantee is executable**: each FR has a test (tasks.md).
- **XI sesh knows what it did**: `sesh doctor` reports the builds it
  runs.
- **ADR**: none. No principle, component boundary, scoping or approval
  rule, or threat-model entry changes; this is a build and operations
  check, in the spirit of ADR 0071 d3 (images named and checked), which
  it does not amend.

Result: pass. Re-checked after Phase 1: pass.

## Project Structure

### Documentation (this feature)

```text
specs/123-make-setup/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── make-setup.md
│   └── build-check.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
scripts/build-stamp.sh          # new: prints the stamp
scripts/dev-images.sh           # labels each image with the stamp
Makefile                        # new target: setup
crates/sesh-cli/build.rs        # new: SESH_BUILD, else the stamp script
crates/sesh-cli/src/build.rs    # new: the stamp, the images a stack runs, the check
crates/sesh-cli/src/host/compose.rs  # Compose::image_label
crates/sesh-cli/src/host/fake.rs     # the fake's labels
crates/sesh-cli/src/setup.rs    # checks before the first question
crates/sesh-cli/src/up/mod.rs   # checks before the first stage
crates/sesh-cli/src/doctor/     # the `build` check
crates/sesh-cli/tests/principles.rs  # the Makefile target and CI labels
.github/workflows/ci.yml        # labels on the images CI builds
README.md                       # Try it names make setup
```

**Structure Decision**: one new CLI module, `build`, holds the stamp
and the check, so setup, up and the doctor share one rule; Docker is
asked only through `Compose`.

## Complexity Tracking

None.
