# Implementation Plan: A person's Google Drive files and documents

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0045

## Summary

`google_docs` is the second feature on the grant specs/039 built. Two
things are built, in this order, each test-first:

1. **A read's answer at the service.** Nothing is read when the person
   answers Google's question about a read: the confirmation keeps its
   state and the agent's next same call carries it, once (FR-001).
2. **`google_docs`.** Seven actions over five of Drive's tools and one
   of Docs', its fake of both servers, its adversarial eval task and
   its stack step.

Then the documents: ADR 0045, the component map, `AGENTS.md`, the
`create-feature` skill, the 037 contracts, the architecture document
and its diagram.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: Postgres: no new table; `confirmations` gains a rule (an allowed read keeps its state until it is used or lapses) and an index. The secret store: a person's OAuth client and refresh token under `google_docs`

**Testing**: `make check` (unit, kernel, conformance and feature tests against `make test-db`); the stack groups in CI

**Target Platform**: the Compose stack (containers on the home server)

**Project Type**: the gateway, the operator's CLI, the stub, in one workspace

**Performance Goals**: a find or a read is one request to Drive; an edit is two (Drive's word on what the file is, then Docs)

**Constraints**: a handler makes its outside calls before its first write; a check reaches nothing outside; no token in a log, an audit row, a result or a card; the conformance walk is untouched

**Scale/Scope**: one feature of seven actions; three asks; no card of its own

## Constitution Check

*Passes; no amendment.*

- **I. One trusted zone**: unchanged. A file's title, owner, snippet
  and text, the servers' tool lists and Google's confirmation message
  are untrusted content.
- **II. One way out**: unchanged. Only the gateway reaches Google; an
  agent gets the feature's own actions and writes no Drive query.
- **III. Secrets**: the grant of specs/039, a second one under this
  feature's name. The feature never sees a token; feature and stack
  tests scan the audit log, results and logs.
- **IV. Per-user isolation**: the grant is found by the owner the
  kernel derived. Negative tests: ben's agent reaches none of ana's
  files with ana connected; the calendar's grant reads no file.
- **V. Approval**: every write is `Ask::Always` with no standing
  rule, and the whole text is on the card. Google's own confirmation
  is the person's alone to answer, on the core's card.
- **VI. Untrusted content**: results carry mapped fields only, markup
  made plain, long text cut or windowed; Drive's type string is turned
  into one of sesh's own words; a link is returned only when it is
  one of Google's own addresses for files. `inject-google_docs`.
- **VII. Local-first**: ADR 0045's named exception, now naming Drive
  and Docs.
- **VIII. One module a component**: `features/google_docs/client.rs`
  alone holds the Drive server's host and the Docs server's; the
  component map says so, and keeps Gmail's markers held by none.

## Project Structure

```text
specs/040-google-docs/
├── spec.md
├── plan.md
├── tasks.md
├── checklists/requirements.md
└── contracts/google-docs-tools.md

crates/sesh-gateway/src/
├── core/confirm.rs, core/kernel/mod.rs, core/tables.rs   FR-001
└── features/google_docs/{mod,actions,client,tests}.rs
crates/sesh-stub-llm/src/fakes/google_docs.rs               the fake; fakes/mod.rs lists every fake server's tools
crates/sesh-cli/src/eval/suite.rs                           inject-google_docs
crates/sesh-cli/tests/{principles.rs,stack/household.rs,stack/eval.rs}
docs/screenshots/cards/google_docs/                         the three asks
```

## Decisions

- **Reads of anything, writes of a Google Doc only.** `drive.readonly`
  reads every file the person can; `documents` edits a Doc;
  `drive.file` creates one. `drive` (everything, to write) is never
  asked for.
- **Direct edits, two bounded shapes.** Text added at the end, or one
  text replaced everywhere: never a position in the document, never a
  regular expression, never a suggestion (`writeControl`).
- **A check reaches nothing outside.** A check that met a missing
  grant would refuse where the person should be shown how to connect.
  What the file is is asked of Drive when the ask's card is drawn (as
  the person) and again by the handler after the yes (as the owner).
- **The feature builds the query.** An agent gives words and a kind
  from a closed list; the words sit inside one quoted string, escaped.
- **One address for every fake MCP server.** A test stack puts every
  faked service at the stub, and every server's path is `/mcp/v1`:
  each fake answers only its own tools and the lists are one list.

## Not known until it runs against Google

`contracts/google-docs-tools.md` "Not said": the limits of `query` and
`textContent`, whether `update_doc`'s replies carry a count, whether a
`text/plain` file becomes a Google Doc without more being asked, and
whether full-text search works under `drive.readonly` on a personal
account. A person records these with a test account.
