# Contract: a feature's crate

This is where the `create-feature` skill and `AGENTS.md` point for
where a feature's files go. What a feature declares is unchanged:
`specs/037-features-and-core/contracts/feature.md` and
`specs/113-features-group/contracts/`.

## The folder

```text
crates/features/<id>/
├── Cargo.toml
└── src/
    ├── lib.rs        # the one declaration: pub static <ID>: Feature
    ├── seed.rs       # only where the conformance walk needs a seed
    ├── tests.rs      # its tests, as today
    └── …             # actions.rs, client.rs, cards.rs, schema.sql, …
```

`<id>` is the feature's id: lowercase words joined by single
underscores.

## `Cargo.toml`

```toml
[package]
name = "sesh-feature-<id with - for _>"
version = "0.1.0"
description = "sesh's <id> feature"
edition.workspace = true
rust-version.workspace = true
license.workspace = true
publish.workspace = true

[features]
testing = ["sesh-gateway-core/testing"]

[dependencies]
sesh-gateway-core.workspace = true
# sesh-core and third-party crates, only those its code names

[dev-dependencies]
sesh-gateway-core = { workspace = true, features = ["testing"] }
# another feature's crate only where a test needs its declaration

[lints]
workspace = true
```

## `src/lib.rs`

Opens with the feature's module comment and `#![forbid(unsafe_code)]`.
Names the core as `sesh_gateway_core::…` and its own modules as
`crate::…`. Where it has a seed:

```rust
#[cfg(any(test, feature = "testing"))]
mod seed;
…
pub static <ID>: Feature = Feature {
    …
    #[cfg(any(test, feature = "testing"))]
    seed: Some(&seed::SEED),
    ..Feature::NONE
};
```

## Adding one

1. The folder above (the `create-feature` skill).
2. One line in the root `Cargo.toml`'s `[workspace.dependencies]`.
3. In `crates/sesh-features`: one line in `[dependencies]`, one in
   `[dev-dependencies]` (with `testing`), one in `REGISTRY` (or
   `TESTS`).
4. Its fake (`crates/sesh-stub-llm/src/fakes/<id>.rs`) and its eval
   task, as today.

## Removing one

Delete the folder, those four lines, its fake and its eval task.
