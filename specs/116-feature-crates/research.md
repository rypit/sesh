# Research: features out of the gateway

Each entry is a decision the plan rests on, why, and what else was
weighed. R1 is a trial; the rest are read from main at ef9168b (the
features group's merge) and from that trial.

## R1. A trial of the move on a scratch copy of main

**Decision**: the move is mechanical for everything a household's
gateway is built from, and the hand work is in the tests.

**What was done**: in a scratch worktree of main (never pushed), a
script moved the folders with `git mv`, rewrote paths by fixed rules
(R2) and wrote a manifest for each crate. Then `cargo check
--workspace`.

**What it showed**:

- The whole workspace's programs built with no further change: 0
  errors. No feature uses anything of the core's that is not already
  `pub`. The reason is on main already: what the core keeps to itself
  is marked `pub(in crate::core)` (about 290 items) and what it offers
  is `pub`; only the test kit and a few test helpers are
  `pub(crate)`. So FR-011 needs no item made public for a feature's
  code, and `pub(in crate::core)` becomes `pub(crate)` in the core's
  own crate with the same meaning.
- With the tests (`--all-targets`), 43 errors in the core and, once
  those were out of the way, a few in six other crates. All are of
  four kinds: (a) a test-only item of the core's that the test kit or
  a feature's tests use exists only under `#[cfg(test)]`, which is now
  false when the core is built for another crate's tests (R3); (b) a
  core test names `crate::features` (24 places in 9 files; R4); (c)
  two paths to files built in by `include_str!` are one folder
  shallower; (d) the CLI's tests, the gallery's example and the
  browser's Chrome test name the old crate paths.
- A feature's declaration has a field that exists only in test builds
  (`Feature::seed`, the conformance walk's seed), set by eleven
  features from their `tests.rs`. Built as a library for the list's
  tests, a feature would have no seed and the walk would quietly check
  less (R5).

**Alternatives considered**: planning from reading alone. Rejected:
the two things that shape the tasks most (nothing to make public; the
seed) are only visible by building.

## R2. The move is a script of renames and fixed rewrites

**Decision**: one script does the moves and the path rewrites, and is
kept outside the repository (`crate_move.py`, in the project's shared
files beside this task's notes), with a mode that applies the same
rewrites to named files.

The moves, each a `git mv`:

| From (`crates/sesh-gateway/`) | To |
| --- | --- |
| `src/core/` (`mod.rs`) | `crates/sesh-gateway-core/src/` (`lib.rs`) |
| `src/features/<id>/` (`mod.rs`) | `crates/features/<id>/src/` (`lib.rs`) |
| `src/features/mod.rs` | `crates/sesh-features/src/lib.rs` |
| `assets/card-icons.*`, `assets/maplibre/` | `crates/sesh-gateway-core/assets/` |
| `assets/DejaVuSans.*` | `crates/features/files/assets/` |
| `examples/card-gallery.rs` | `crates/sesh-features/examples/` |
| `tests/browser_chrome.rs` | `crates/features/browser/tests/` |

The rewrites, as text, in the moved Rust files only:

| Where | From | To |
| --- | --- | --- |
| the core | `pub(in crate::core)` | `pub(crate)` |
| the core | `pub(in crate::core::` | `pub(in crate::` |
| the core | `crate::core::` | `crate::` |
| a feature | `crate::features::<itself>::` | `crate::` |
| a feature | `crate::features::<other>::` | `sesh_feature_<other>::` |
| a feature | `crate::core::` | `sesh_gateway_core::` |
| a feature | `crate::<macro>!` for the core's six exported macros | `sesh_gateway_core::<macro>!` |
| the list | `pub mod <id>;` | removed |
| the list | `&<id>::`, `super::<id>::` | `sesh_feature_<id>::` |
| the list | `crate::core::` | `sesh_gateway_core::` |

`cargo fmt` runs after, since a longer or shorter path can move a line
break.

**Rationale**: FR-020 asks for a move git can follow, and the runs
group is being built in `runs/`, `relay/`, `agents/` and the scheduler
against the old layout. With renames, git carries its edits to the new
places on a merge; where both sides touched a line (an import), taking
the other side's line and applying the same rewrite to that file
settles it without judgement.

**Alternatives considered**:

- Keeping `crate::core::…` spelled as it is by aliasing the core crate
  as `core` in every feature (`use sesh_gateway_core as core;`) and
  the crate to itself in the core. No file's text would change, but
  every path would read as if the core were inside the feature, and
  it shadows the language's own `core`. Rejected for what it leaves
  behind.
- A non-standard crate shape with no `src/` (`[lib] path = "lib.rs"`),
  so `features/<id>/x.rs` stays a real path. Rejected: every tool and
  reader expects `src/`; the short names are kept another way (R7).

## R3. The test kit goes behind a cargo feature of the core's

**Decision**: `sesh-gateway-core` has `[features] testing = []`. The
module `testing` (the test database, `world`, `fakes`, `probe`,
`linked`, `corpus`, the conformance walk) and each test-only item
another crate's tests need are compiled under `#[cfg(any(test, feature
= "testing"))]`; the kit's own items are `pub`. A crate switches it on
only in `[dev-dependencies]`. Items only the core's own tests use stay
`#[cfg(test)]`.

The test-only items outside `testing/` that need the switch, as the
trial found them: in `declare.rs` the field `Feature::seed`, its
default in `Feature::NONE`, the trait `Seed` and the type `Ids`; in
`credentials.rs` the test-only `impl Secrets`; in `cards/model/` the
module `hostile` and its re-exports and `render::check` with its three
helpers; `cards::SAMPLE_CALLED`; `runs::scheduler`'s re-export of the
kit's `Reply` and `RuntimeFailed`; `seams::webui::fake`;
`data::connect_admin`; `Kernel::take_over_for_test`. The moved tests
(R4) add a few more, found as each is moved.

Cargo's resolver (3 here) switches a dev-dependency's features on only
when tests, examples or benches are being built, so `cargo build -p
sesh-gateway`, which is what the image runs, builds the core without
`testing`. Two things hold that (contracts/test-kit.md): a principle
check that no manifest names `testing` outside `[dev-dependencies]`
and none makes it a default, and a `make check` guard that asks cargo
what the program is built from.

**Alternatives considered**:

- A separate crate for the test kit (`sesh-gateway-testing`).
  Rejected: the kit builds kernels and reaches the core's private
  parts (`data::connect_admin`, `Kernel`'s fields); as another crate it
  would need all of that made public for real.
- Leaving the kit in every build. Rejected by the owner's own words
  ("nothing in a real build reaches it") and FR-014.

## R4. Where each core test that names a real feature goes

**Decision**: each moves to `crates/sesh-features/src/together/`, a
test module of the list's crate, under its own name. The body moves
as it is; what it calls in the core that is not public is offered
behind `testing` at its own place, not copied.

| On main (under `core/`) | What it names | To (`together/`) |
| --- | --- | --- |
| `testing/conformance.rs` `every_registered_feature_conforms` | `REGISTRY` | `conforms.rs` |
| `testing/mod.rs` `every_schema_part_can_be_recorded` | `REGISTRY`, `TESTS` | `tables.rs` |
| `data.rs` `every_agent_column_of_the_core_and_the_features_is_a_uuid` | `REGISTRY` | `tables.rs` |
| `declare.rs`, the part of the schema test that prints the real registry's schema | `REGISTRY` | `tables.rs`, as a test of its own; the part on a made-up feature stays |
| `commands.rs`, one assertion (no feature takes the core's command id) | `REGISTRY` | `commands.rs`, as a test of its own |
| `cards/model/mod.rs` `every_card_fits_one_phone_screen` | `REGISTRY` | `cards.rs` |
| `cards/tests.rs`, seven tests over the gallery | `REGISTRY` | `cards.rs` |
| `cards/tests.rs` `a_grant_opens_only_so_many_cards…` | `memory::MEMORY` | `cards.rs` |
| `cards/list.rs`, its tests | `google_contacts::GOOGLE_CONTACTS` | `lists.rs` |
| `agents/tests.rs`, four tests of the tool list | `REGISTRY` | `tools.rs` |

The tests already in `features/mod.rs` (the list's own, and
`the_test_features_conform`) move with the file.

**Rationale**: the owner settled that they move to the registry crate.
Moving a test whole keeps what it checks; a test split in two (the
schema test, the command's assertion) keeps both halves, each where
its subject is.

**Alternatives considered**: turning each into a function of the kit
that takes a list of features, called by a one-line test in the
list's crate. It would keep the bodies in the core, but most of these
tests name particular features' cards and tools by their words
("schedule/ask-propose-weekly"), which is exactly what the core must
not hold. Rejected for those; the conformance walk already has this
shape and keeps it.

## R5. A feature's seed

**Decision**: each feature crate has `[features] testing =
["sesh-gateway-core/testing"]`. A feature with a seed keeps it in
`src/seed.rs`, compiled under `#[cfg(any(test, feature = "testing"))]`,
and its declaration sets `seed` under the same condition. The list's
crate turns `testing` on for every feature in its
`[dev-dependencies]`. Every feature crate has the switch, seed or not,
so there is one rule and one check.

A feature built without its `testing` while the core has it (another
crate's tests switched the core's on) still builds: every declaration
is written over `Feature::NONE`, which supplies `seed: None`.

**What must not happen**: the walk running over a list whose features
have no seed. The walk already refuses a feature with an action that
takes an id and no seed ("must have one"); the plan adds an assertion
in `conforms.rs` that the features which had a seed on main have one
in the list's test build, by count.

**Alternatives considered**: running the walk in each feature's own
tests and only a summary in the list's crate. Rejected: the owner
named the walk over the registry as a test that moves to the registry
crate, and one walk over the real list is the stronger check.

## R6. Each crate's dependencies

**Decision**: a crate lists what its own code names. The script reads
each feature's source for the gateway's present dependencies and puts
what only its tests name under `[dev-dependencies]`; the result is
checked once with `-W unused_crate_dependencies` and corrected by
hand. The core keeps the gateway's present list, less what only the
features use (`pdf-writer`, `crc32fast`, `flate2` where only `files`
writes documents); `sesh-gateway` keeps what `main.rs`, `forward.rs`
and `proxy.rs` name. Versions and features stay in
`[workspace.dependencies]`, so nothing in `Cargo.lock` changes but the
new members.

A feature's `[dependencies]` may name `sesh-core` (the shared types:
`sesh_core::FieldKind` and the like), which the core is built on and
re-uses in its public types. FR-003 allows exactly that.

## R7. What names the old place, and how each follows

**Decision**: full paths change; short names stay
(contracts/short-names.md).

| Where | What changes |
| --- | --- |
| `crates/sesh-cli/tests/principles.rs` | its two readers gather the four places under today's short names; rows that name a moved root's `mod.rs`; messages; four new checks |
| `crates/sesh-cli/src/eval/suite.rs`, `src/config.rs` (tests) | `sesh_features::…`, `sesh_gateway_core::…`; `sesh_gateway::proxy` stays |
| `crates/sesh-cli/tests/stack/{main,browser}.rs` | the Chrome test's path and package |
| `deploy/sesh.Dockerfile` | every member's manifest reaches the dependency layer through a manifests stage; placeholders for nested crates |
| `Makefile` | `screenshots` runs the example from `sesh-features`; the guard `no-test-kit-in-the-program` joins `check` |
| `.github/workflows/ci.yml` | the cards' path filter; the Chrome test's package |
| `.github/workflows/badges.yml` | nothing: `-p sesh-gateway -- features` still works |
| `scripts/vendor-maplibre.sh`, `scripts/subset-icons.py` | the assets' folder |
| `scripts/vulnhunter.py`, `.github/vulnhunter/scan.md` | sample paths; the test kit's folder |
| `.claude/skills/create-feature/SKILL.md`, `architecture-review/SKILL.md` | where a feature goes; the example path |
| `AGENTS.md`, `README.md`, `NOTICE`, `docs/architecture/solutions-architecture.md` | the map and the words about adding and removing a feature |
| comments in moved code that give a full path | the new path |

Past specs, ADRs before 0110 and `docs/research/` keep their paths
(FR-023). The architecture diagram does not change: no component is
added, removed or renamed, and nothing talks to anything new.

## R8. How "nothing changed" is shown

**Decision**: three comparisons against main at ef9168b, kept under
`target/116/` and reported in the pull request:

1. `sesh-gateway features` and `sesh-gateway schema` (and the schema
   with `SESH_GATEWAY_TEST_FEATURES=1`): byte for byte.
2. Every test's name by crate (`cargo test --workspace -- --list`),
   with the module path's crate prefix normalised: every name on main
   is present after; the only new names are the layout checks and the
   two tests split out of others (R4).
3. `make screenshots-check`: no picture differs. The gallery writes
   the tools' words and every card's fixtures, so this also covers
   what the first comparison does not print.

The tools' and commands' full schemas are not printed by any command
on main; they are covered by the tool-list tests that move (R4), the
conformance walk and the stack groups, which are unchanged.

## R9. The image's build

**Decision**: `deploy/sesh.Dockerfile` gets a small stage that copies
`crates/` and deletes everything but `Cargo.toml` files; the Rust
stage copies that stage's tree for its dependency layer. BuildKit
keys a `COPY --from` layer by its content, so the dependency layer is
rebuilt only when a manifest changes, as today. The placeholder loop
makes `src/main.rs` and `src/lib.rs` beside every `Cargo.toml` it
finds, nested ones too. The cargo command, which
`scripts/ci-binaries.sh` reads from the file, is unchanged.

**Alternatives considered**: twenty-two more `COPY` lines. Rejected:
adding a feature would then be a Dockerfile change, and a forgotten
line fails only in the image (the spec's edge case).

## R10. Merging with the runs group and the other open work

**Decision**: whichever of this and the runs group is merged second
merges main and makes every check pass again before the owner is
asked. If this is second: merge main; for a file both changed, take
main's content at the file's new place and apply the script's rewrite
mode to it, then `cargo fmt`. If the runs group is second it does the
same with the script, which this task hands it. The folder store's
branch, PR 226 and PR 266 do the same when they are next brought up
to main; none is touched here.
