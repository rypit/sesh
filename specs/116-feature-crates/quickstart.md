# Quickstart: checking the crate move

Everything runs in a checkout with Docker for the tests' Postgres
(`make test-db`). One `cargo test` process at a time.

## Before the change (once, on main)

```sh
cargo build --locked -p sesh-gateway
mkdir -p target/116
target/debug/sesh-gateway features > target/116/features.main.json
target/debug/sesh-gateway schema   > target/116/schema.main.json
SESH_GATEWAY_TEST_FEATURES=1 target/debug/sesh-gateway schema > target/116/schema-tests.main.json
cargo test --locked --workspace -- --list > target/116/list.main.txt
```

## After it

```sh
cargo build --locked -p sesh-gateway
target/debug/sesh-gateway features | diff - target/116/features.main.json
target/debug/sesh-gateway schema   | diff - target/116/schema.main.json
SESH_GATEWAY_TEST_FEATURES=1 target/debug/sesh-gateway schema | diff - target/116/schema-tests.main.json
```

Expected: no output from any `diff` (SC-002).

```sh
cargo test --locked --workspace -- --list > target/116/list.after.txt
```

Expected: every test name of `list.main.txt`, with the crate and
module it moved from set aside, is in `list.after.txt`; the names only
in the second are the layout checks and the two tests split out of
others (research R4, R8). The pull request gives the counts by crate
(SC-004).

## What proves each story

| Story | Check |
| --- | --- |
| 1 | In `crates/features/web/src/actions.rs` add `use sesh_feature_memory::MEMORY;`: `cargo check -p sesh-feature-web` fails with an unresolved crate; take it out. `cargo test -p sesh-cli --test principles` passes, with `a_feature_is_built_from_the_core_alone`, `the_core_is_built_from_no_feature` and `the_folders_the_workspace_and_the_list_name_the_same_features` |
| 2 | the three `diff`s above; `make screenshots-check`; `git diff -M --stat main -- crates/sesh-gateway-core/src/runs crates/sesh-gateway-core/src/relay crates/sesh-gateway-core/src/agents` shows renames whose changed lines are paths only |
| 3 | `cargo test -p sesh-gateway-core` passes with no feature built; `cargo test -p sesh-features` runs `every_registered_feature_conforms` and the gallery's tests; `make no-test-kit-in-the-program` |
| 4 | `rg -n "sesh-gateway/src/(core|features)" --glob '!specs/**' --glob '!docs/decisions/0[0-9][0-9][0-9]-*' --glob '!docs/research/**' .` finds nothing but ADR 0110's own account of the move; `the_checks_read_every_file_of_the_gateway` passes |
| 5 | `cargo build --workspace`, then `touch crates/features/weather/src/lib.rs && cargo build --workspace 2>&1 \| grep Compiling`: `sesh-feature-weather`, `sesh-features`, `sesh-gateway` and nothing else of the gateway's; `cargo test -p sesh-feature-weather` runs only its tests |

## The whole change

```sh
make check
make screenshots-check
make images IMAGES="gateway stub"
```

and, in CI on the pull request, every job: `check`, the images, the
card pictures and each stack group, `browser_chrome_stack` with the
Chrome test built from the browser's crate.
