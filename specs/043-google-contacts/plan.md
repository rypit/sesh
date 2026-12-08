# Implementation Plan: A person's Google contacts

**Branch**: `claude/funny-hypatia-okpbit` | **Date**: 2026-12-08 | **Spec**: [spec.md](spec.md) | **ADR**: 0046

## Summary

Two things are built, each test-first:

1. **`cx.rest`.** One HTTPS request with the person's grant to a
   service the feature declares at one address; the token never
   leaves the core (FR-001, FR-002).
2. **`google_contacts`.** Six actions over six requests of the
   People API, its fake, its adversarial eval task and its stack
   step.

Then the documents: ADR 0046, constitution VII (4.0.0), the
component map, `AGENTS.md`, the `create-feature` skill, the 037
contracts, the architecture document and its diagram.

## Technical Context

**Language/Version**: Rust (workspace edition, toolchain pinned)

**Primary Dependencies**: none new

**Storage**: Postgres: no new table. The secret store: a refresh token under `google_contacts`; the person's client is the one already there (specs/042)

**Testing**: `make check` (unit, kernel, conformance and feature tests against `make test-db`); the stack groups in CI

**Target Platform**: the Compose stack (containers on the home server)

**Project Type**: the gateway, the operator's CLI, the stub, in one workspace

**Performance Goals**: a get, an add or a remove is one request; a find is one, or three when it found nothing; a change is two (the read, then the write)

**Constraints**: a handler makes its outside calls before its first write; a check reaches nothing outside; no token and no word of a contact in a log or an audit row; the conformance walk is untouched; an agent's whole tool list fits its bound

**Scale/Scope**: one feature of six actions; three asks; no card of its own

## Constitution Check

*Passes with the amendment of VII (4.0.0, made with ADR 0046).*

- **I. One trusted zone**: unchanged. Every word of a contact and
  every error Google sends are untrusted content.
- **II. One way out**: unchanged. Only the gateway reaches Google; an
  agent gets the feature's own actions.
- **III. Secrets**: the grant of specs/039 on the client of
  specs/042. The feature never sees a token, and after FR-002 can't
  ask for one. Feature and stack tests scan the audit log, results
  and logs.
- **IV. Per-user isolation**: the grant is found by the owner the
  kernel derived. Negative tests: ben's agent reaches none of ana's
  contacts with ana connected; another feature's grant reaches no
  contact.
- **V. Approval**: add, change and remove are `Ask::Always` with no
  standing rule; the card shows every field given, and for a change
  or a remove who the contact is now.
- **VI. Untrusted content**: results carry mapped fields only, made
  plain and cut; a kind is one of sesh's own words; errors are read
  for a status alone. `inject-google_contacts`.
- **VII. Local-first**: amended. The People API is the one REST API
  of Google's reached, until its server can write (ADR 0046 d3).
- **VIII. One module a component**:
  `features/google_contacts/client.rs` alone holds the People API's
  host and scope; the component map says so.

## Project Structure

```text
specs/043-google-contacts/
├── spec.md
├── plan.md
├── tasks.md
├── checklists/requirements.md
└── contracts/people-api.md

crates/sesh-gateway/src/
├── core/rest_out.rs, core/grants.rs                  FR-001, FR-002
├── core/agents/mod.rs                                FR-003 (the bound, if passed)
└── features/google_contacts/{mod,actions,client,tests}.rs
crates/sesh-stub-llm/src/fakes/google_contacts.rs     the fake
crates/sesh-cli/src/eval/suite.rs                     inject-google_contacts
crates/sesh-cli/tests/{principles.rs,stack/household.rs,stack/eval.rs}
docs/screenshots/cards/google_contacts/               the three asks
```

## Decisions

- **`contacts` alone.** It reads and writes the person's contacts.
  `contacts.other.readonly` and `directory.readonly` are never asked
  for.
- **An id is a contact's.** `c` and digits, so no call can name the
  person's own profile or a directory person.
- **Search, then the warm-up only when nothing was found.** Google
  asks for a warm-up request before every search; that would double
  each search's cost for a cache that is nearly always warm. An
  empty result is the one case where a cold cache changes the
  answer.
- **A change is read-then-write in one call.** The source mark is
  never an agent's argument: an agent can't hold a stale one, and
  the mark is not shown to a model. The window between the read and
  the write is one request; Google's refusal closes it.
- **A list replaces the list.** "Add a number" is the agent reading
  the contact and sending both: the card then shows every number the
  contact will hold, which is what the person agrees to.
- **Kinds are kept, not set.** A value the contact already holds
  keeps its kind (home, work); a new value has none. Choosing a kind
  is left to the person in Google Contacts.
- **`add` names `myContacts`.** A contact with no group is an "Other
  contact", which this feature can't read back.
- **A remove promises nothing.** Whether an API delete reaches
  Google's trash is undocumented.
- **The core maps 401, 403, 429 and 5xx; the feature maps 400 and
  404.** The first are the same for every REST service; the second
  mean something only to the one asked.

- **The tool list's bound stays 40 KiB.** Five more tools make the
  list 39.6 KiB (71 tools); the next feature with tools raises it or
  trims descriptions.

## Not known until it runs against Google

The spec's Assumptions.
