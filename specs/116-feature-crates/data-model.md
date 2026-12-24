# Data model: features out of the gateway

## Stored

Nothing. No table, column, step, right or setting changes, and no
file an operator writes. `sesh-gateway schema` prints the same bytes
before and after (research R8).

## The crates (what this change is about)

| Crate | Folder | Holds | `[dependencies]` of sesh's own | `[dev-dependencies]` of sesh's own |
| --- | --- | --- | --- | --- |
| `sesh-core` | `crates/sesh-core` | the types the CLI and the gateway share (unchanged) | none | none |
| `sesh-gateway-core` | `crates/sesh-gateway-core` | the core: what a feature declares into; the test kit behind `testing` | `sesh-core` | none |
| `sesh-feature-<id>` | `crates/features/<id>` | one feature: its declaration, code, tables, fixtures, tests, seed | `sesh-gateway-core`, and `sesh-core` where it names it | `sesh-gateway-core` with `testing`; another feature's crate where a test puts its declaration in a registry |
| `sesh-features` | `crates/sesh-features` | `REGISTRY`, `TESTS`, `registry()`, `list_json()`; the tests over every feature; the gallery's example | `sesh-gateway-core`, every feature crate | `sesh-gateway-core` and every feature crate, each with `testing` |
| `sesh-gateway` | `crates/sesh-gateway` | the program: `main.rs`, `forward.rs`, `proxy.rs` | `sesh-core`, `sesh-gateway-core`, `sesh-features` | none |
| `sesh-cli` | `crates/sesh-cli` | the operator's CLI (unchanged) | `sesh-core` | `sesh-features`, `sesh-gateway-core`, `sesh-gateway` (its proxy's argument parser), for its tests |

Rules, each held by a check (contracts/layout.md):

- A feature crate's `[dependencies]` name no feature crate, not
  `sesh-features` and not `sesh-gateway`. Its `[dev-dependencies]`
  name neither `sesh-features` nor `sesh-gateway`.
- `sesh-gateway-core` names no feature crate, `sesh-features` or
  `sesh-gateway` in any section.
- The folders under `crates/features/`, the feature crates in
  `[workspace.dependencies]`, the feature crates `sesh-features`
  depends on, and the ids in `REGISTRY` and `TESTS` are the same set.
- A feature crate's package is `sesh-feature-` and its folder's name
  with `_` written `-`; the folder's name is the feature's id.

## Cargo features (switches)

| Crate | Feature | Turns on | Switched on by |
| --- | --- | --- | --- |
| `sesh-gateway-core` | `testing` | the module `testing` and the test-only items the kit and other crates' tests use | `[dev-dependencies]` only |
| `sesh-feature-<id>` | `testing` | the feature's `seed` (where it has one) and `sesh-gateway-core/testing` | `sesh-features`' `[dev-dependencies]`; a feature's own tests have it by `cfg(test)` |

No crate has a default feature.

## A feature's declaration

Unchanged in every field. `Feature::seed` exists when the core is
built with `testing` or for its own tests; a feature sets it under
`#[cfg(any(test, feature = "testing"))]` from `seed.rs`.

## Short names

A file is still called by its short name in documents and in the
principle checks' rows (contracts/short-names.md):

| Short name | File |
| --- | --- |
| `core/<path>` | `crates/sesh-gateway-core/src/<path>` (`core/lib.rs` was `core/mod.rs`) |
| `features/<id>/<path>` | `crates/features/<id>/src/<path>` (`features/<id>/lib.rs` was `…/mod.rs`) |
| `features/lib.rs` | `crates/sesh-features/src/lib.rs` (was `features/mod.rs`) |
| `main.rs`, `forward.rs`, `proxy.rs` | `crates/sesh-gateway/src/…` |
