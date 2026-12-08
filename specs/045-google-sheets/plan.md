# Implementation Plan: A person's Google Sheets

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0047 | **Contract**: [contracts/google-sheets-tools.md](contracts/google-sheets-tools.md)

## Summary

One more feature, `google_sheets`, shaped as `google_docs` is: a
declaration, typed actions, and a `client.rs` that is the only module
holding the Sheets server's host and scope. No change to the core
but the tool list's bound.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: none (no table, no index); the grant is the core's

**Testing**: `make check`; `household_work_stack`, `eval_stack`, `eval_failing_stack`; `make screenshots`

**Target Platform**: the Compose stack

**Project Type**: the gateway (a feature), the stub (its fake), the CLI (wiring)

**Constraints**: the feature names no other feature; nothing an agent writes becomes a request's shape; cells are outside text; no token reaches the feature

**Scale/Scope**: about the size of `google_docs`: `mod.rs`, `actions.rs`, `client.rs`, `tests.rs`, the fake, the eval task, a stack step

## Constitution Check

*Passes with ADR 0047.* II: the gateway is the only way to the
spreadsheet. V: every change waits for the person's yes. VI: cells
are data. VII: wording amended (4.0.1), no new exception. VIII: one
module holds the server; the component map gains its row. X: feature
tests, the conformance walk, the adversarial task, the stack step.

## Project Structure

```text
specs/045-google-sheets/
├── spec.md, plan.md, tasks.md
├── contracts/google-sheets-tools.md
└── checklists/requirements.md

crates/sesh-gateway/src/features/google_sheets/
├── mod.rs        # the declaration: actions, asks, samples, the grant
├── actions.rs    # typed arguments, checks, handlers, the cards' "about"
├── client.rs     # the server, the scope, the tools, ranges, the mapping
└── tests.rs
crates/sesh-gateway/src/features/mod.rs          # the registry line
crates/sesh-gateway/src/core/agents/mod.rs       # the tool list's bound
crates/sesh-stub-llm/src/fakes/google_sheets.rs  # the fake server
crates/sesh-stub-llm/src/{fakes/mod.rs,main.rs}  # its place; the injected script
crates/sesh-cli/src/{up/compose.rs,host/fake.rs,eval/suite.rs}
crates/sesh-cli/tests/{principles.rs,stack/household.rs,stack/eval.rs}
```

## Design notes

- **Ranges** are parsed, never passed on: `client::range` takes the
  agent's text, splits the tab at the last `!`, checks the cell part
  against the contract's shapes and writes it back with the tab
  quoted. What Google gets is sesh's text.
- **Cells written** are an untagged enum (text, number, true/false);
  the card's "Cells" is built by the handler's `about`, a line a row,
  so the person sees each one.
- **The card's title and "There now"** are read as the person when
  the card is drawn (`about`), as `google_docs` names its document.
- **`insert`** finds the tab's `sheetId` by its name in the same
  call, after the yes; a missing tab is refused there, and its card
  is not drawn.
- **Outputs** are small and rebuilt from checked fields; Google's
  own strings are returned only as cells and titles, made plain.
