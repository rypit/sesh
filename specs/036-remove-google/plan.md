# Implementation Plan: Remove Google

**Branch**: `claude/zealous-pascal-qk9t80` | **Date**: 2026-12-04 | **Spec**: [spec.md](spec.md) | **ADR**: 0042

## Summary

A deletion with clear edges, guard first. The guard (no source reaches
Google) and the shared connector names change first and fail; then the
gateway's Google code and cards go, then what named it elsewhere, then
the CLI, the fakes, the eval and the stack tests, then the documents.

## Technical Context

**Language/Version**: Rust (workspace edition)

**Primary Dependencies**: none new, none removed (every crate Google used is used elsewhere)

**Storage**: no schema step. `page_grants.page` may hold `agenda` rows for an hour after an upgrade; they open nothing.

**Testing**: `make check`; the stack tests in CI (no Docker in the session that makes this change)

**Constraints**: no behaviour change outside Google; no stored secret touched

## Constitution Check

*Passes.*

- **I, II, III**: fewer paths, none added. No secret is read or moved.
- **IV**: unchanged; one per-owner grant kind (Google's) is no longer read.
- **V**: the draft card's Send, the one card button that was an approval, goes with it; every remaining change asks as before.
- **VI**: unchanged.
- **VII**: fewer outside calls. The principle's wording stays (ADR 0042, decision 5).
- **VIII**: Google leaves the component map's allowed modules; its markers stay as a guard.
- **IX**: unchanged.
- **X**: the checks that go are those of the removed feature only; the guard of FR-009 is added. No guarantee loses its check.

## Complexity Tracking

None.
