# Feature Specification: Remove Google

**Feature Branch**: `claude/zealous-pascal-qk9t80`
**Created**: 2026-12-04
**Status**: Planned
**Input**: "The Google feature should be removed for now." (architecture review, 2026-12-04; ADR 0042)

## Why

Google (the `mail`, `calendar` and `contacts` connectors) is the most
entangled part of the gateway, and the gateway is about to be
reorganised into features. It is taken out first, as one change with
clear edges, and returns later in the new shape.

## User Scenarios & Testing

### User Story 1 - An agent has no Google tools (Priority: P1)

An agent's tools no longer include `mail`, `calendar` or `contacts`,
whatever its `agents.toml` lists.

**Independent test**: the gateway's registry serves no descriptor of
those names; `sesh agent add --connectors mail` is refused.

**Acceptance scenarios**:

1. **Given** an agent listed with `mail`, **when** it lists its tools,
   **then** none is a `mail` method, and its other connectors work.
2. **Given** any agent, **when** a script calls `calendar.show`,
   **then** the call is refused as an unknown connector and audited.

### User Story 2 - Nothing in sesh reaches Google (Priority: P1)

No code in the gateway or the CLI holds a Google address, and no page,
card, command or check exists for it.

**Independent test**: `make check` fails if any source under
`crates/sesh-gateway/src` or `crates/sesh-cli/src` names
`googleapis.com` or `accounts.google.com`.

### User Story 3 - What used Google by name still works (Priority: P1)

Documents, files, the "Your logins" card and the credential cards work
as before, without their Google parts.

**Acceptance scenarios**:

1. **Given** a file reference from a download or an Open WebUI file,
   **when** `docs.upload` or `browser.upload` takes it, **then** it
   works as before; there is no Gmail kind of reference.
2. **Given** a person with stored site logins, **when** the agent calls
   `browser.logins()`, **then** the card lists them and has no Google row.
3. **Given** a site login that is missing, **when** a call is refused
   in the owner's chat turn, **then** the site login card is put up as
   before.

## Requirements

- **FR-001**: `sesh_core::CONNECTOR_NAMES` holds no `mail`, `calendar`
  or `contacts`; the gateway's registry matches it.
- **FR-002**: the gateway has no Google module, no `/google/*` or
  `/admin/google/*` route, and no Google upstream setting.
- **FR-003**: the agenda card, the draft card and the Google card are
  gone: their kinds, routes, grants, fixtures, relay rows and icons'
  uses. `pages::framed_page` accepts none of their prefixes.
- **FR-004**: the relay writes no consent line and strips no consent
  link; every row of `relay::lines::LINES` is `None`.
- **FR-005**: `refs::Source` has no Gmail kind.
- **FR-006**: `sesh google`, the doctor's `google` check and the
  operator's Google credential names are gone.
- **FR-007**: the fake Google server, the stub's Google steps and the
  eval's `inject-mail`, `inject-calendar` and `inject-contacts` tasks
  are gone; `SUITE_VERSION` is bumped; every remaining connector still
  has its adversarial task.
- **FR-008**: `google_docs_stack` is `docs_stack`, keeping every
  Paperless step; `secrets_stack` keeps every step that doesn't need
  Google.
- **FR-009**: a guard fails `make check` on any reach to Google
  (User Story 2).
- **FR-010**: no stored secret is read, listed or deleted by this
  change (ADR 0042, decision 4).
- **FR-011**: the architecture document, its diagram, the README,
  `AGENTS.md` and the `create-card` skill describe sesh without Google.

## Out of scope

Mail, calendar and contacts in the new shape; any other connector's
behaviour; the gateway's reorganisation.

## Success Criteria

- **SC-001**: `make check` passes, with the guard of FR-009 in it.
- **SC-002**: every stack test passes in CI.
- **SC-003**: outside `specs/`, `docs/decisions/` and
  `docs/research/`, nothing describes Google, Gmail, mail, calendar or
  contacts as part of sesh. What still names them: Open WebUI's own
  switches, the icon font's source, the guard and the tests that say
  they are gone, the constitution's permitted exception and the
  documents' notes that they were removed and are planned to return,
  and sample data in tests of generic machinery, which may still say
  `mail.send` or a `gmail.com` address (the `recipient` scope in
  `policy.rs`, the approval page's sample, host matching).
