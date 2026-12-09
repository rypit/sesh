# Implementation Plan: A person's Google Slides

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-09 | **Spec**: [spec.md](spec.md) | **ADR**: 0047 | **Contract**: [contracts/google-slides-tools.md](contracts/google-slides-tools.md)

## Summary

One more feature, `google_slides`, shaped as `google_sheets` is: a
declaration, typed actions, and a `client.rs` that is the only module
holding the Slides server's host and scope. No change to the core
but the tool list's bound.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new (`sha2`, already the gateway's, names a new slide)

**Storage**: none (no table, no index); the grant is the core's

**Testing**: `make check`; `household_work_stack`, `eval_stack`, `eval_failing_stack`; `make screenshots`

**Target Platform**: the Compose stack

**Project Type**: the gateway (a feature), the stub (its fake), the CLI (wiring)

**Constraints**: the feature names no other feature; nothing an agent writes becomes a request's shape; slide text is outside text; no token reaches the feature

**Scale/Scope**: about the size of `google_sheets`

## Constitution Check

*Passes with ADR 0047, which already decides this feature.* II: the
gateway is the only way to the presentation. V: every change waits
for the person's yes. VI: slide text is data. VII: no new exception.
VIII: one module holds the server; the component map gains its row.
X: feature tests, the conformance walk, the adversarial task, the
stack step.

## Project Structure

```text
specs/046-google-slides/
├── spec.md, plan.md, tasks.md
├── contracts/google-slides-tools.md
└── checklists/requirements.md

crates/sesh-gateway/src/features/google_slides/
├── mod.rs        # the declaration: actions, asks, samples, the grant
├── actions.rs    # typed arguments, checks, handlers, the cards' "about"
├── client.rs     # the server, the scope, the tools, ids, the requests, the mapping
└── tests.rs
crates/sesh-gateway/src/features/mod.rs          # the registry line
crates/sesh-gateway/src/core/agents/mod.rs       # the tool list's bound
crates/sesh-stub-llm/src/fakes/google_slides.rs  # the fake server
crates/sesh-stub-llm/src/{fakes/mod.rs,main.rs}  # its place; the injected script
crates/sesh-cli/src/{up/compose.rs,host/fake.rs,eval/suite.rs}
crates/sesh-cli/tests/{principles.rs,stack/household.rs,stack/eval.rs}
```

## Design notes

- **The batch update is built in `client.rs`**, one function a
  request kind, each from checked values; an action composes at most
  three. No argument of any action is a request, an index into text
  or a field mask.
- **A new slide's ids are sesh's**: the slide and its placeholders
  are named in the one request that creates them, so the title and
  body are written in the same request (no second call, nothing half
  made). The name is `sesh_` and 20 hexadecimal digits of a SHA-256
  over the arguments and the clock.
- **`set_text` reads the slide after the yes** to find the box and
  whether it holds text: Google refuses to delete from an empty box.
  The box must be a shape of that slide or its speaker notes.
- **`move_slide` and `remove_slide` read the presentation after the
  yes**: the id must be one of its slides (a `deleteObject` would
  otherwise remove any object), and a move needs where the slide
  stands. Their checks stay pure; their cards are drawn only for a
  slide that is there.
- **The card** names the presentation as Google does (`about`, read
  as the person), and shows the slide's own text for a move and a
  removal, the box's present text for `set_text`.
- **Outputs** are small and rebuilt from checked fields.

## Notes

- The four unchecked items of the checklist are left so on purpose,
  as in this repository's earlier specs.
