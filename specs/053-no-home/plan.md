# Implementation Plan: No home

**Branch**: `claude/project-thread-6hk7pk` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md) | **ADR**: [0051](../../docs/decisions/0051-a-place-by-its-name-in-one-call.md) (a shared map lookup in the core)

## Summary

- **D1** (`features/places/`): `Nearby` gains required `latitude` and
  `longitude`; the two settings and `NO_HOME` go; `client.rs` takes the
  point (`at`) in place of `home`.
- **D2** (`features/weather/mod.rs`): `Forecast`'s coordinates become
  required; the two settings, `ONE_OF_TWO` and `NO_HOME` go.
- **D3** (`crates/sesh-core`): `User.home` and `HOME_MAX_CHARS` go;
  `identity.rs` draws no "Home:".
- **D4** (`crates/sesh-cli`): `sesh user set` loses `--home` and
  `--no-home`; `up/compose.rs` loses `stub_home`; `principles.rs` lets
  `compose.rs` name neither feature; the eval's forecast prompts name
  the town's coordinates.
- **D5** (`crates/sesh-stub-llm`): the scripted forecasts pass the
  stub town's coordinates; the whoami script reads no home.
- **D6** The words: each tool's `place` says where the place comes
  from; the execute tool's example uses `web.search`.
- **D7** (ADR 0051): `Nearby` and `Forecast` take `place` or
  `latitude` and `longitude`. Nominatim's protocol moves from
  `places/client.rs` to `core/seams/geocode.rs` (`find`, `first`,
  `around`, read into `Place`); both features declare its `NOMINATIM`
  (`core::seams::SHARED`), and the conformance walk admits a shared
  service declared as the core declares it. Each `client.rs`'s
  `locate` looks the whole name up and takes the first match with
  coordinates. `nearby` returns `{around, places}`; `forecast` adds
  `place`. `principles.rs`' map names the seam as Nominatim's module;
  the places fake answers both (Varden); the stub's scripted forecasts
  and the eval's forecast prompts name Varden.

## Testing

Feature: `places/tests.rs`, `weather/tests.rs` (the point is required
and used; no home setting). Unit: `sesh-core` (a `home` field is
refused), `identity.rs`, `user.rs`, `up` (stub mode gives no feature a
home). Stack: `household_stack`'s identity test drops `--home`.
