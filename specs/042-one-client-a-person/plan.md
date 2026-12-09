# Implementation Plan: One client a person, for every grant at an authority

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0045 (d7, amended)

## Summary

A person's OAuth client is kept once for an authority, not once a
feature. One change to the core, test-first:

1. Where the client is kept names the authority and the person
   (`credentials::client_key`), never a feature.
2. Forget the client disconnects every feature of the registry at that
   authority first, each audited, then deletes the client
   (`Kernel::grant_forget_client`); the card's confirmation says so.

No feature changes. Then the documents and the stack's household
group, which now types sam's client once.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: the secret store: `GRANT__CLIENT__<AUTHORITY>__G<digest of the person>` holds the client; each feature's refresh token stays at `<FEATURE>__<NAME>__G<digest>`. No table.

**Testing**: `make check`; `household_work_stack`

**Target Platform**: the Compose stack

**Project Type**: the gateway

**Constraints**: the core names no feature (it walks the registry); nothing typed is echoed; no value in a log, an audit row or a card; no migration (ADR 0043 d30)

**Scale/Scope**: `core/credentials.rs`, `core/grants.rs`, `core/cards/connect.rs`

## Constitution Check

*Passes; no amendment.*

- **III. Secrets**: the client is still only in the secret store, read
  only by the gateway, typed on the core's one-time form. It is now
  one value a person instead of one a feature: fewer copies.
- **IV. Per-user isolation**: the key is a digest of the person; ben's
  card never finds ana's client (tested).
- **V. Approval**: unchanged. A consent is still one feature's, for
  its own scopes; connecting one connects no other (tested).
- **VIII. One module a component**: unchanged; the OAuth endpoints are
  still reached only by `core/seams/oauth.rs`.
- **I, II, VI, VII**: untouched.

## Project Structure

```text
specs/042-one-client-a-person/{spec,plan,tasks}.md, checklists/requirements.md
crates/sesh-gateway/src/core/
├── credentials.rs            client_key(authority, owner)
├── grants.rs                 grant_keys, grant_forget, grant_forget_client
├── grants/tests.rs           the two new tests
├── cards/connect.rs          forget; the confirmation's words
└── testing/linked.rs         two more test features with a grant
crates/sesh-cli/tests/stack/{support,household}.rs   one client typed
```

## Decisions

- **The client's key can't be a feature's credential's.** It has four
  parts (`GRANT__CLIENT__<AUTHORITY>__G…`); a feature's has at most
  three, so no feature id or credential name can collide with it.
- **Forgetting the client disconnects all.** A grant is bound to the
  client it was made with: without the client its refresh token can't
  be used. Leaving such grants stored would show features as connected
  that can't work. The client is deleted last, so a failure part-way
  leaves the card that can finish it.
- **Disconnect is one feature's.** It never touches the client.
- **No replace.** Save is offered only when no client is stored, as
  before.
- **No migration.** A client stored under a feature by an earlier
  build is not read; the person types it once more.
