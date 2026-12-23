# Implementation Plan: Features out of the gateway: the core, each feature and the list of features are crates of their own

**Branch**: `claude/project-thread-hzkpwd` | **Date**: 2026-12-23 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/116-feature-crates/spec.md`

## Summary

On main the gateway is one crate, `crates/sesh-gateway`, with two
folders (ADR 0043 d1): `src/core/`, which names no feature, and
`src/features/`, one folder a feature, listed once in
`features::REGISTRY`. Nothing but a test that reads the source
(`crates/sesh-cli/tests/principles.rs`) keeps a feature from naming
another, and the core's tests name real features in nine files.

This plan makes the two folders crates, and the list a third:

- **`crates/sesh-gateway-core`** (`sesh_gateway_core`): what
  `src/core/` holds, its `mod.rs` become `lib.rs`. It depends on no
  crate of sesh's but `sesh-core`.
- **`crates/features/<id>`** (`sesh-feature-<id>`, twenty of them):
  what `src/features/<id>/` holds, its `mod.rs` become `src/lib.rs`.
  Its `[dependencies]` name `sesh-gateway-core` and, where it uses
  them, `sesh-core` and third-party crates.
- **`crates/sesh-features`** (`sesh_features`): what
  `src/features/mod.rs` holds (`REGISTRY`, `TESTS`, `registry()`,
  `list_json()`), the tests about the features taken together, and the
  card gallery's example.
- **`crates/sesh-gateway`**: `main.rs`, `forward.rs`, `proxy.rs` and a
  `lib.rs` that names only the last two.

The move is made by a script of `git mv`s and fixed path rewrites
(research R2), so git follows each file and the same rewrites can be
applied to another branch's files after a merge. A trial of it in a
scratch copy of main (research R1) built the whole workspace's
programs with no other change: the features already use only what the
core marks `pub`, because everything else in the core is
`pub(in crate::core)` today. What is left is by hand:

- the core's test kit (`testing/`) and the few test-only items it and
  the features' tests use go behind the core's cargo feature `testing`
  (`#[cfg(any(test, feature = "testing"))]`), on only in
  `[dev-dependencies]`;
- a feature's conformance seed moves out of its `tests.rs` into
  `src/seed.rs` behind the feature crate's own `testing` feature, so
  the walk over the real list still seeds every feature;
- the core's tests that name a real feature (24 places in 9 files)
  move to `crates/sesh-features/src/together/`, and what they need of
  the core is offered behind the same switch;
- the principle checks read the new crates under the short names they
  use today, and four new checks hold the layout: each feature's
  dependencies, the core's, where the test kit is switched on, and
  that the folders, the workspace and the list agree;
- the build files, scripts, workflows, skills and documents follow,
  and ADR 0110 records the decision.

Nothing an install runs changes: no table, setting, command, tool,
card, word or image name.

## Technical Context

**Language/Version**: Rust (stable, the pinned toolchain), edition 2024; every new crate has `#![forbid(unsafe_code)]` and `[lints] workspace = true`.

**Primary Dependencies**: none new. The gateway's present dependencies are divided among the crates by what each one's code names (research R6); `Cargo.lock` gains only the new workspace members.

**Storage**: none. No table, column, step or right changes; `sesh-gateway schema` prints the same bytes.

**Testing**: `cargo test -p sesh-gateway-core` (the core alone, with its test features), `cargo test -p sesh-feature-<id>` (one feature), `cargo test -p sesh-features` (the features together: the conformance walk, the gallery, the tables, the tools), `cargo test -p sesh-cli` (the principle and spec checks, the eval's suite), `make check` for all of it with the tests' Postgres (`make test-db`); `make screenshots-check`; the stack groups in CI, `browser_chrome_stack` now building `-p sesh-feature-browser --test browser_chrome`.

**Target Platform**: the gateway in its container; the workspace on a developer's machine and in CI.

**Project Type**: a restructuring of one service's crates. No behaviour changes.

**Performance Goals**: a change to one feature rebuilds that crate, `sesh-features`, `sesh-gateway` and the CLI's tests, and neither `sesh-gateway-core` nor another feature (SC-005). A clean build links the same code; no runtime cost is expected and none is measured beyond the stack tests passing.

**Constraints**: a pure move (FR-020): in `runs/`, `relay/`, `agents/` and the scheduler only the place and the paths of moved things change, because the runs group is built beside this. No re-export keeps an old path alive (FR-006). Past specs and ADRs are not edited.

**Scale/Scope**: about 125,000 lines of Rust in about 250 files move; 20 feature crates, 2 other new crates; 24 references in 9 core test files move to the list's crate; 11 seeds move; about 40 paths in checks, scripts, workflows, skills and documents follow.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principle | Complies | How |
| --- | --- | --- |
| I. The control plane is the only trusted zone | Yes | The gateway is the same program made of the same code. Every new crate is trusted-plane Rust with `unsafe` forbidden. |
| II. One way out | Yes | No route, tool or surface changes. A feature still gets only the narrowed handles of its context; now the compiler also keeps it from another feature. |
| III. Agents never see secrets | Yes | Untouched. The secret store's seam stays in the core. |
| IV. Per-user isolation | Yes | Untouched: the kernel derives the owner as before, and every isolation test still runs (FR-016). |
| V. Side effects need approval | Yes | Untouched. |
| VI. Agent-authored content never becomes trusted implicitly | Yes | Untouched. |
| VII. Local-first | Yes | No new outside service. |
| VIII. Adopt before build | Yes | Each adopted component is still reached through exactly one module; the component map keeps its rows and reads the new crates (FR-024). No dependency is added. |
| IX. Swappable inference | Yes | Untouched. |
| X. Every guarantee is executable | Yes | No check is dropped or weakened (FR-016); each check that reads source is shown to still read all of it (FR-024); four checks and one build guard are added for the layout (FR-010, FR-013, FR-014). |
| XI. sesh knows what it did | Yes | Untouched. |

Additional constraints: languages (Rust, `unsafe` forbidden) hold for
each new crate; the repository still holds no household data; no
secret is written; minimum versions are untouched.

Workflow: this spec went specify, clarify, plan; tasks, analyze and
checklist follow before code. Tests first: the four layout checks are
written and seen failing on main's layout before the move.

**ADR**: the change moves a component boundary's place (the gateway's
two parts), so it carries **ADR 0110, "The gateway's core, each
feature and the list of features are crates"**, in
`docs/decisions/0110-the-gateways-core-each-feature-and-the-list-are-crates.md`,
amending ADR 0043 d1 (the two parts were folders of one crate). It
is written in its task
(`tasks.md`), not before. No principle changes, so the constitution is
not amended.

**Post-design re-check**: the design below adds no exception. The one
new surface is the core's `testing` cargo feature; it is off by
default, switched on only in `[dev-dependencies]`, and a check and a
build guard hold that (contracts/test-kit.md).

## Project Structure

### Documentation (this feature)

```text
specs/116-feature-crates/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── layout.md          # the crates, what each may depend on, the checks
│   ├── feature-crate.md   # a feature crate's shape: manifest, lib.rs, seed
│   ├── test-kit.md        # the core's `testing` switch and what is behind it
│   └── short-names.md     # how documents and checks name a moved file
├── checklists/
└── tasks.md               # /speckit-tasks
```

### Source Code (repository root)

```text
Cargo.toml                         # members: + crates/features/*, sesh-features,
                                   # sesh-gateway-core; one [workspace.dependencies]
                                   # line a new crate
crates/
├── sesh-gateway-core/             # was crates/sesh-gateway/src/core/
│   ├── Cargo.toml                 # [features] testing = []
│   ├── assets/                    # card-icons.*, maplibre/ (built into cards)
│   └── src/
│       ├── lib.rs                 # was core/mod.rs
│       ├── testing/               # the test kit, behind `testing`
│       └── …                      # every other module, where it was under core/
├── features/
│   └── <id>/                      # was crates/sesh-gateway/src/features/<id>/
│       ├── Cargo.toml             # sesh-feature-<id>; [features] testing
│       ├── assets/                # files only: DejaVuSans.*
│       ├── tests/                 # browser only: browser_chrome.rs
│       └── src/
│           ├── lib.rs             # was mod.rs: the one declaration
│           ├── seed.rs            # the conformance seed, behind `testing`
│           └── …
├── sesh-features/                 # was crates/sesh-gateway/src/features/mod.rs
│   ├── Cargo.toml
│   ├── examples/card-gallery.rs   # was crates/sesh-gateway/examples/
│   └── src/
│       ├── lib.rs                 # REGISTRY, TESTS, registry(), list_json()
│       └── together/              # the tests over every feature, moved
│           ├── mod.rs
│           ├── cards.rs           # from core cards/tests.rs, cards/model/mod.rs
│           ├── lists.rs           # from core cards/list.rs
│           ├── tools.rs           # from core agents/tests.rs
│           ├── tables.rs          # from core data.rs, declare.rs, testing/mod.rs
│           ├── commands.rs        # from core commands.rs
│           └── conforms.rs        # from core testing/conformance.rs
├── sesh-gateway/
│   ├── Cargo.toml                 # sesh-gateway-core, sesh-features, what main uses
│   └── src/{main.rs,lib.rs,forward.rs,proxy.rs}
├── sesh-cli/
│   ├── Cargo.toml                 # dev: + sesh-features, sesh-gateway-core
│   ├── src/eval/suite.rs          # reads sesh_features, sesh_gateway_core
│   └── tests/
│       ├── principles.rs          # reads the new crates; four new checks
│       └── stack/{main.rs,browser.rs}
└── …                              # sesh-core, sesh-converter, sesh-stub-llm,
                                   # sesh-executor-supervisor: untouched

deploy/sesh.Dockerfile             # manifests of every member, placeholders
Makefile                           # screenshots from sesh-features; the guard
.github/workflows/{ci,badges}.yml  # paths and package names
scripts/{vendor-maplibre.sh,subset-icons.py,vulnhunter.py}
.github/vulnhunter/scan.md
.claude/skills/{create-feature,architecture-review}/SKILL.md
AGENTS.md README.md NOTICE docs/architecture/solutions-architecture.md
docs/decisions/0110-….md, README.md, 0043 (one "Amended by" line)
```

**Structure Decision**: the layout the owner settled, with the names
the clarifications chose. A feature's crate has the usual shape
(`Cargo.toml`, `src/lib.rs`); the workspace takes `crates/features/*`
as members by a glob, so a feature's workspace line is its one
`[workspace.dependencies]` line.

## The work, in order

1. **Baseline** (research R8): from main, keep what `sesh-gateway
   features` and `sesh-gateway schema` print (with and without the test
   features), and the list of every test by crate.
2. **The layout checks, failing** (contracts/layout.md): four tests in
   `principles.rs` and their planted cases; on main's layout they fail
   because there is no `crates/features`.
3. **The move** (research R2): the script's `git mv`s and rewrites; the
   manifests; the gateway's `lib.rs` and `main.rs`; the embedded files'
   paths. The programs build. One commit, renames only plus the
   rewritten paths.
4. **The principle checks read the new places**
   (contracts/short-names.md): `sources("sesh-gateway")` gathers the
   core crate as `core/…`, each feature crate as `features/<id>/…`, the
   list's crate as `features/lib.rs` and the program's files by name;
   rows naming `mod.rs` of a moved root name `lib.rs`. Each check's
   planted case still fails; a new assertion counts the files read
   against main's count.
5. **The test kit's switch** (contracts/test-kit.md): gate `testing/`
   and the test-only items; make the kit's items `pub`; each feature's
   seed to `src/seed.rs` behind its own `testing`.
6. **The tests that name real features move** (research R4) to
   `sesh-features/src/together/`, each with its name kept; what each
   needs of the core is offered behind `testing`, nothing wider.
7. **Features' own tests**: the three that name another feature take
   it as a dev-dependency; the browser's Chrome test moves to its
   crate.
8. **Everything that names the old place follows** (research R7), the
   image's build file first.
9. **ADR 0110**, the decisions' index, ADR 0043's "Amended by" line;
   `AGENTS.md`, the `create-feature` skill, the architecture document.
10. **Proof**: the baseline compared (0 bytes differ), the tests
    counted, `make check`, `make screenshots-check`, the images built,
    the rebuild after one feature's change read, the guard that the
    program has no test kit, a line in one feature naming another seen
    failing. Then CI, every stack group included.

## Complexity Tracking

No constitution violation to justify. Two things are more than the
smallest possible move and are here on purpose:

| Addition | Why needed | Simpler alternative rejected because |
|-----------|------------|-------------------------------------|
| A `testing` cargo feature on each feature crate, and `src/seed.rs` | The conformance walk over the real list runs in `sesh-features`, where a feature is built as an ordinary library and its `#[cfg(test)]` seed would not exist | Leaving seeds in `#[cfg(test)]` would make the walk skip every seeded check without failing; building seeds into the program puts test code in what a household runs |
| A manifests stage in the image's build file | The dependency layer needs every member's `Cargo.toml`; twenty more `COPY` lines would have to change with every feature added or removed | A line per crate makes adding a feature a Dockerfile change, which the spec's "its folder and a few lines" does not allow for |
