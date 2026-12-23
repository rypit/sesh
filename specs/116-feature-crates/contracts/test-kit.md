# Contract: the core's test kit

## The switch

`sesh-gateway-core` has `[features] testing = []`, off by default. With
it, or in the core's own test build, the core has:

- `sesh_gateway_core::testing`: the test database (`database`,
  `with_schemas`, `TestDb`, `ROLE`), `world` (`world`, `World`, the
  agents' ids and tokens, `TestCard`), `fakes` (`FakeRuntime`,
  `FakeChats`, `FakeStore`, `FakeRouter`, `FakeService`), `probe` (the
  test features `PROBE` and `PROBE_WORK`), `linked`, `corpus`, and
  `conformance::check`;
- the test-only items the kit or another crate's tests use, each at
  its own place: `declare::{Seed, Ids}` and `Feature::seed`;
  `cards::model::{HOSTILE, hostile_card, hostile_texts}` and
  `cards::model::render::check`; `cards::SAMPLE_CALLED` and the sample
  helpers the moved card tests call; `seams::webui::fake`;
  `data::connect_admin`; the test-only `impl Secrets`;
  `Kernel::take_over_for_test`; `runs::scheduler::{Reply,
  RuntimeFailed}`.

The condition is always written `#[cfg(any(test, feature =
"testing"))]`. An item only the core's own tests use stays
`#[cfg(test)]`.

## Who may switch it on

A crate's `[dev-dependencies]`, and nothing else: no `[dependencies]`,
no `[build-dependencies]`, no default feature. A feature crate's own
`testing` passes it on, and is itself switched on only by
`sesh-features`' `[dev-dependencies]`.

## What holds it

- `the_test_kit_is_switched_on_only_for_tests` (contracts/layout.md).
- `make check`'s `no-test-kit-in-the-program`.
- The image builds `cargo build --locked --release -p sesh-gateway …`,
  which builds no test target, so cargo does not turn a
  dev-dependency's features on.

## What the kit may not become

A way round the core's privacy. An item is offered behind the switch
only when a test in another crate calls it; what it returns or takes
is not widened beyond what that test uses. Nothing behind the switch
is used by code that is not a test, a seed or the gallery's example.
