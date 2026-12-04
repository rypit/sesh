# The old gateway (reference only)

This is the gateway as it was before specs/037 (ADR 0043), kept only as
a reference while its features are ported onto the core and into
`crates/sesh-gateway/src/features/`. Its folders are as they were under
`crates/sesh-gateway/` (`src/`, `examples/`, `tests/`); `src/lib.rs` and
`src/main.rs` are copies of the files the new gateway replaced.

It is not built, not tested and not kept working: nothing in the
workspace compiles or reads it. Port a feature from it, then delete what
that feature replaced here. The whole folder is deleted when the last
feature is ported (specs/037 task T028).
