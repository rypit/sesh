# 0110. The gateway's core, each feature and the list of features are crates

- **Status**: Proposed
- **Date**: 2026-12-23
- **Feature**: specs/116-feature-crates
- **Supersedes / Amends**: amends ADR 0043 (decision 1: the gateway's
  two parts were two folders of one crate; decision 2: a feature was
  one folder of that crate; decision 10: the one list of features was
  that crate's `features::REGISTRY`)

## Context

ADR 0043 made the gateway two parts, a core that names no feature and
features that name no other, as two folders of one crate,
`crates/sesh-gateway/src/core/` and `…/src/features/`. Nothing in the
language held the rule. A test that reads the source
(`crates/sesh-cli/tests/principles.rs`) looked for one feature's name
in another's code, and the core kept what features may not use behind
`pub(in crate::core)`; but every feature was compiled with every other,
and the core's own tests named real features in nine files (the
conformance walk over the registry, the card gallery, the tool list,
the tables).

The owner, 2026-12-23: "I don't like features actually living inside
of gateway. Why not have a top level sesh-features directory". He
settled the move the same day in the architecture review, with one
crate for each feature: at about 43,000 lines of features with their
tests, a change to one feature rebuilt all of them.

## Decision

1. **Four kinds of crate.** The core is `sesh-gateway-core`
   (`crates/sesh-gateway-core`). Each feature is its own crate,
   `sesh-feature-<id>`, in `crates/features/<id>`, the folder being
   the feature's id. The list of features is `sesh-features`
   (`crates/sesh-features`): `REGISTRY`, `TESTS`, `registry()` and
   `list_json()`, as they were. `crates/sesh-gateway` keeps the
   program: `main.rs`, and the forwarder and the proxy it runs as its
   other commands.
2. **What each is built from.** Of sesh's own crates a feature's
   `[dependencies]` name `sesh-gateway-core` and, where its code names
   them, the shared types (`sesh-core`): never another feature, the
   list or the program. The core names none of them in any section.
   The list is built from the core and every feature; the program from
   the core and the list. So a feature that names another, and a core
   that names a feature, do not build.
3. **A feature's tests may take another feature's declaration.** Where
   a test needs two features in its registry (three do: the library's
   with memory, the files' with the library, the schedule's with the
   job), the other's crate is a dev-dependency with none of its
   features switched on. A feature's tests never depend on the list or
   the program.
4. **The core's test kit is behind a switch.** `sesh-gateway-core` has
   a cargo feature, `testing`, off by default: with it (or in the
   core's own test build) the core has its module `testing` (the test
   database, the world, the fakes, the test features, the conformance
   walk) and the test-only items the kit and other crates' tests use.
   A crate switches it on only under `[dev-dependencies]`. A program
   is built without it, because cargo turns a dev-dependency's
   features on only when tests are built.
5. **A feature's seed is behind the feature's own switch.** Each
   feature crate has a cargo feature `testing` that turns the core's
   on and nothing else. A feature that gives the conformance walk a
   seed keeps it in `seed.rs`, compiled under that switch or in its
   own tests. Only the list's `[dev-dependencies]` switch a feature's
   `testing` on, so the walk over the real list seeds every feature
   and no program holds a seed.
6. **The tests about the features taken together live with the list.**
   Every test of the core's that named a real feature or the registry
   is in `crates/sesh-features/src/together/` under its own name; the
   core's own tests use only its test features. What such a test, or a
   feature's own test, calls of the core's that an ordinary build
   keeps private is passed on by the kit (`testing::kept`), each for a
   named test, never made public for an ordinary build.
7. **Nothing stands in for the old layout.** No crate re-exports
   another to keep a path alive. The CLI's tests read the features from
   `sesh-features` and the core's types from `sesh-gateway-core`.
8. **Short names stay.** `core/<path>` is a file of the core crate's
   `src/`, `features/<id>/<path>` a file of a feature crate's `src/`
   (`lib.rs` is a moved root's `mod.rs`). `AGENTS.md`'s map says so
   once; the principle checks read the four places under those names,
   so their rows are unchanged, and a check fails if a file of the
   gateway's is in none of them.
9. **Checks hold it.** `crates/sesh-cli/tests/principles.rs`:
   `a_feature_is_built_from_the_core_alone`,
   `the_core_is_built_from_no_feature`,
   `the_test_kit_is_switched_on_only_for_tests`,
   `the_folders_the_workspace_and_the_list_name_the_same_features`,
   `the_checks_read_every_file_of_the_gateway`; and `make check`'s
   `no-test-kit-in-the-program`, which asks cargo what the program is
   built from. The check that reads the source for a feature's name in
   another's code stays: it also sees strings and SQL.
10. **The image's build takes its manifests from the tree.** A stage
    of `deploy/sesh.Dockerfile` keeps only the `Cargo.toml` files under
    `crates/`, for the layer that builds the dependencies; adding or
    removing a feature changes no line of the build file.

Nothing an install runs changes: the same program, commands, tools,
cards, tables, settings and image names, and no migration.

## Choices left for the owner

- **The names.** `sesh-gateway-core`, because `sesh-core` is already
  the crate of types the CLI and the gateway share. The alternatives:
  `sesh-kernel` (but the kernel is one module of the core), or renaming
  today's `sesh-core` to something like `sesh-types` and giving the
  core its name (clearer in the end, and a change to every crate and
  every open branch). `sesh-features` for the list, after his "a top
  level sesh-features directory"; the alternative is
  `crates/features/registry`, beside the features it lists.
- **A feature's tests naming another feature** (decision 3). The
  alternative is to move those three features' tests to the list's
  crate, which keeps every feature crate's manifest free of other
  features and takes the tests away from the code they test.
- **A cargo feature on every feature crate** (decision 5). The
  alternatives: run the conformance walk in each feature's own tests
  and keep only a summary with the list (no switch, but no one walk
  over the real list); or build seeds into the program (no switch, and
  test code in what a household runs).
- **The manifests stage** (decision 10). The alternative is one `COPY`
  line for each crate's manifest, as before, twenty-two more of them,
  changed with every feature.

## Alternatives considered

- **One crate for all the features, beside a core crate.** It would
  keep the core free of features and the features out of the program's
  crate, and was the first shape discussed. A feature could still name
  another, held only by the source-reading check, and a change to one
  would still rebuild all. The owner chose one crate each.
- **A separate crate for the test kit.** The kit builds kernels and
  reaches the core's private parts; as another crate it would need
  those made public for every build.
- **Keeping `crate::core::…` spelled as it was** by naming the core
  crate `core` inside each feature. No moved file's text would change,
  but each path would read as if the core were inside the feature, and
  the name shadows the language's own `core`.

## Consequences

- A feature's tests run alone (`cargo test -p sesh-feature-<id>`), the
  core's without any feature (`-p sesh-gateway-core`), and the walk
  and the gallery's checks with the list (`-p sesh-features`).
- A change to one feature rebuilds that feature, the list and the
  programs, not the core or another feature.
- Work in progress against the old layout (the runs group, the folder
  store, voice) is brought up to main once; git follows each file to
  its new place, and the move's path rewrites are a script
  (specs/116 research R2, R10).
- The core's public surface is now a crate's API: what it offers
  features is what it marked `pub` before the move, and everything it
  kept behind `pub(in crate::core)` is `pub(crate)`.
- The next change the review settled, the core's cards into built-in
  features, has a place to put them: a crate each, like any feature.
