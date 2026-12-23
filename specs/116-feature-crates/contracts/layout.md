# Contract: the gateway's crates and what each may depend on

## The crates

`crates/sesh-gateway-core`, `crates/features/<id>` (one a feature),
`crates/sesh-features`, `crates/sesh-gateway`. The workspace's members
include `crates/features/*`; each new crate has one line in
`[workspace.dependencies]` (`path` and `version`), as `sesh-core` and
`sesh-gateway` have.

Who may depend on whom (an arrow is "is built from"):

```text
sesh-gateway ──► sesh-features ──► sesh-feature-<id> ──► sesh-gateway-core ──► sesh-core
      └────────────────────────────────────────────────────────┘
```

A feature's tests may also be built from another feature's crate, to
put its declaration in a test's registry. Nothing else points
sideways or back.

## What the compiler refuses

- A feature's code naming another feature, `sesh-features` or
  `sesh-gateway`: the crate is not among its dependencies.
- The core naming a feature or the list, in code or tests: the same.
- A feature using what the core has not marked `pub`.

## The checks (`crates/sesh-cli/tests/principles.rs`)

Each reads the manifests as TOML and has a planted case that fails.

| Check | Fails when |
| --- | --- |
| `a_feature_is_built_from_the_core_alone` | a feature crate's `[dependencies]` name a crate of sesh's other than `sesh-gateway-core` and `sesh-core`; or its `[dev-dependencies]` name `sesh-features` or `sesh-gateway`; or a dev-dependency on another feature is on more than its declaration (it switches a feature of that crate on) |
| `the_core_is_built_from_no_feature` | `sesh-gateway-core`'s manifest names a `sesh-feature-…` crate, `sesh-features` or `sesh-gateway` in any section |
| `the_test_kit_is_switched_on_only_for_tests` | any manifest of the workspace names the feature `testing` of `sesh-gateway-core` or of a feature crate outside `[dev-dependencies]`; or a crate lists `testing` among its defaults; or a feature crate's `testing` does not turn on `sesh-gateway-core/testing`; or `sesh-features` does not switch `testing` on for every feature crate in its `[dev-dependencies]` |
| `the_folders_the_workspace_and_the_list_name_the_same_features` | the folders under `crates/features/`, the `sesh-feature-…` lines of `[workspace.dependencies]`, `sesh-features`' dependencies and the ids `sesh-features` lists (read from its source: `sesh_feature_<id>::`) differ; or a package's name is not its folder's; or a feature crate's `src/lib.rs` is missing `#![forbid(unsafe_code)]` |

The existing check `the_core_names_no_feature_and_a_feature_names_no_other`
stays as it is, reading the new places: it also covers strings and
SQL, which the compiler does not.

## The guard (`make check`)

`no-test-kit-in-the-program`: asks cargo what `sesh-gateway` is built
from for an ordinary build (`cargo tree -p sesh-gateway -e
normal,build -f '{p} {f}'`) and fails if any of sesh's crates has
`testing` among its features.
