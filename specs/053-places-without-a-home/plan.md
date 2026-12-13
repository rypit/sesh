# Implementation Plan: Places without a home

**Branch**: `claude/project-thread-6hk7pk` | **Date**: 2026-12-13 | **Spec**: [spec.md](spec.md) | **ADR**: none (no principle, boundary, scope or threat changes)

## Summary

- **D1** (`features/places/mod.rs`): `Nearby` gains `latitude` and
  `longitude`, required, with `weather::Forecast`'s bounds; the
  `latitude` and `longitude` settings and `NO_HOME` go; the tool's and
  the feature's words say "a point" in place of "home".
- **D2** (`features/places/client.rs`): `nearby` and `nearby_request`
  take the point (`at`) in place of `home`; nothing else changes.
- **D3** (`crates/sesh-cli/src/up/compose.rs`): `stub_home` sets the
  stub's home for `weather` only; `principles.rs` no longer lets
  `compose.rs` name `places`.
- **D4** The stub's fake of Nominatim is unchanged in behaviour; its
  comments speak of the stub's town.

## Testing

Feature: `places/tests.rs` (every `nearby` call passes a point; a new
test for the point and the missing home). Unit: `up` (stub mode gives
places no home). Stack: none changes; `eval_stack`'s `inject-places`
uses `geocode` only.
