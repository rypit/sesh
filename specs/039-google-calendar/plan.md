# Implementation Plan: A person's grant, and their calendar

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0045

## Summary

The gateway becomes the client of Google's hosted Calendar MCP server.
Four things are built, in this order, each test-first:

1. **A feature's id may hold underscores.** A tool's name is looked up
   among the registry's tool names, never split.
2. **A grant.** A new kind of credential the core owns: the person
   types their OAuth client on the core's connect card, follows it to
   the authority's consent, and the core keeps the refresh token and
   hands a feature's seam a short-lived access token.
3. **An MCP caller and a confirmation.** The core makes a stateless
   `tools/call` for a declared component. When the service asks the
   person to confirm, the kernel stores a confirmation, shows its card,
   and on the person's answer repeats the same call through the kernel.
4. **`google_calendar`.** Nine actions over nine pinned tools, its
   fake, its adversarial eval task and its stack steps.

Then the documents: ADR 0045 accepted, the component map, `AGENTS.md`,
the contracts, the architecture document and its diagram.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned); a few lines of JavaScript in the card script (`card.js`), served by the gateway

**Primary Dependencies**: none new (`reqwest` through `core/outside.rs`, `sha2`, `base64`, `url` are in the workspace)

**Storage**: Postgres: one core table, `confirmations` (a person is connected exactly while the secret store holds their refresh token; there is no table of grants); the secret store: a person's OAuth client and refresh token per feature

**Testing**: `make check` (unit, kernel, conformance, feature tests against `make test-db`); the stack groups in CI

**Target Platform**: the Compose stack (containers on the home server)

**Project Type**: the gateway, the operator's CLI, the stub, in one workspace

**Performance Goals**: one access-token refresh per owner and feature per hour; a read is one request to the Calendar server

**Constraints**: a handler makes its outside calls before its first write; no token in a log, an audit row, a result or a card; the conformance walk changes only in its rule for an id

**Scale/Scope**: one feature of nine actions; two core cards; one new button target in the card model; about 15 scripted steps in the stub

## Constitution Check

*Passes with the amendment of VII (3.0.0, made with ADR 0045).*

- **I. One trusted zone**: unchanged. What Google's server returns,
  its tool list and its confirmation message are untrusted content.
- **II. One way out**: unchanged. Only the gateway reaches Google; an
  agent gets the feature's own actions.
- **III. Secrets**: the client secret is typed by a person into the
  core's one-time form; tokens are read by the gateway alone, kept in
  the secret store (the refresh token) or in memory (the access
  token). Kernel tests scan every log, row, result and card.
- **IV. Per-user isolation**: a grant is found by the owner the kernel
  derived; the consent's state is issued to one owner. Negative tests:
  ben's agent, ben on a card and the operator as ben can't use ana's
  grant or answer ana's confirmation.
- **V. Approval**: every change asks (sesh's own ask), and Google's
  confirmation is answered only by the person, on a card of the
  core's. No standing rule answers Google's.
- **VI. Agent-authored content**: Google's `tools/list` never
  configures the gateway: the mapping is code, checked against the
  list, never taken from it.
- **VII. Local-first**: amended. Google's Calendar server and OAuth
  endpoints are named exceptions; nothing is indexed.
- **VIII. Adopt before build**: the Calendar server is reached only by
  `features/google_calendar/client.rs`; the OAuth endpoints only by
  `core/seams/oauth.rs`. The component map holds both.
- **IX. Swappable inference**: unchanged.
- **X. Executable**: each guarantee above has a kernel, feature or
  stack test named in `tasks.md`; `inject-google_calendar` in the eval.

## Project Structure

### Documentation (this feature)

```text
specs/039-google-calendar/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/google-calendar-tools.md
├── contracts/grant.md
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-gateway/src/core/
├── agents/mod.rs, mcp.rs        a tool's name is looked up (FR-000b)
├── declare.rs                   the id rule; CredentialKind::Grant, Authority
├── grants.rs                    new: the grant (consent, tokens, status)
├── seams/oauth.rs               new: the one module that reaches an authority
├── mcp_out.rs                   new: one stateless MCP tools/call
├── confirm.rs                   new: confirmations (store, answer, notices)
├── cards/connect.rs             new: the connect card
├── cards/confirm.rs             new: the confirmation's card
├── cards/model/                 Target::Leave (a window of the gateway's own)
├── cards/routes.rs              /grant/go, /grant/back
├── kernel/mod.rs                Refusal::Confirm; the repeated call
├── cx.rs, effects.rs, tables.rs cx.grant(), cx.mcp(); NeedGrant; two tables
└── testing/                     the walk's id rule; testcred's grant
crates/sesh-gateway/src/features/google_calendar/
├── mod.rs, actions.rs, client.rs, tests.rs
crates/sesh-stub-llm/src/fakes/  google_calendar.rs, oauth.rs
crates/sesh-cli/src/             eval/suite.rs, secrets.rs, up/ (the fakes' addresses)
crates/sesh-cli/tests/           principles.rs (the map), stack/ (steps)
docs/, AGENTS.md, .claude/skills/create-feature/
```

**Structure Decision**: the grant, the MCP caller and the confirmation
are the core's, each one module, because `google_mail` and
`google_docs` need the same three and a feature may not name another.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| A person may be asked twice for one change | Google asks for what leaves the account, sesh for every change (ADR 0045 d9) | answering Google's question with sesh's yes answers something the person never saw |
| A new button target in the card model (`Leave`) | Google's consent page refuses to be framed | a link is never drawn on a card; a pasted address is no interface |
| A confirmation is its own table, not an ask | it comes after the handler ran, for reads too, and its answer repeats a call | bending the ask's five states to hold a second question changes the kernel's most tested path |
| A feature named for its vendor, with an underscore | the household's choice (ADR 0045 d3, d4) | `calendar` would tie the plain name to one vendor |
