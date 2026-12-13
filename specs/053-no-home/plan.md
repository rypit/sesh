# Implementation Plan: No home

**Branch**: `claude/project-thread-6hk7pk` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md) | **ADR**: none (no principle, boundary, scope or threat changes)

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
- **D6** The words: each tool's `latitude` says where the point comes
  from; the execute tool's example uses `web.search`.

## Testing

Feature: `places/tests.rs`, `weather/tests.rs` (the point is required
and used; no home setting). Unit: `sesh-core` (a `home` field is
refused), `identity.rs`, `user.rs`, `up` (stub mode gives no feature a
home). Stack: `household_stack`'s identity test drops `--home`.
