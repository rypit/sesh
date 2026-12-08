# Feature Specification: One client a person, for every grant at an authority

**Feature Branch**: `claude/funny-hypatia-okpbit` (restarted from main once specs/041 merged)
**Created**: 2026-12-08
**Status**: Draft
**Input**: "I want google oauth once and to reuse it." The person chose: one client, consent each (the client's id and secret are typed once a person; each feature is then connected with one consent for its own scopes and keeps its own grant). (ADR 0045 d7, amended.)

## Why

A person's OAuth client at Google is one thing: the operator makes it
once, for that person. sesh keeps it once a feature, so a person with
a calendar, documents and mail types the same id and secret three
times, and a fourth feature means a fourth. Nothing is gained by it:
the client says who sesh is to Google, never what a feature may reach.
What a feature may reach is its grant, and that stays its own.

## User Scenarios & Testing

### User Story 1 - A person types their client once (Priority: P1)

Ana connected her calendar last week: she typed her client's id and
secret, then consented. Today her agent needs her mail. The connect
card for Gmail already knows her client: it shows Connect, she
consents for mail, and it is connected.

**Why this priority**: it is the whole change.

**Independent Test**: with two features that declare a grant at one
authority, save ana's client on the first one's connect card; the
second one's card stands at "a client, not connected" and its Connect
ends in a grant of its own.

**Acceptance Scenarios**:

1. **Given** ana saved her client on any feature's connect card,
   **When** she opens another feature's connect card at the same
   authority, **Then** it shows Connect and never the form.
2. **Given** ana consented for one feature, **Then** another feature
   at the same authority is still not connected: its calls show its
   own connect card, and its consent asks for its own scopes only.
3. **Given** ben has saved no client, **Then** ana's is never his:
   his cards show the form.
4. **Given** a feature whose grant is at another authority, **Then**
   ana's client at the first is not offered to it.

### User Story 2 - Forgetting the client is said plainly (Priority: P2)

Ana's operator made her a new client. On a connect card that shows
Forget the client, a line says that everything connected with it is
disconnected. She presses it: every feature she connected at that
authority is disconnected (each grant revoked there if it answers),
and the client is gone. She types the new one, once.

**Acceptance Scenarios**:

1. **Given** ana connected two features with one client, **When** she
   disconnects one, **Then** the other stays connected and the client
   stays.
2. **Given** one feature is connected and she opens another's card
   (a client, not connected), **When** she presses Forget the client,
   **Then** both are disconnected, the client is deleted, and each
   feature's forgetting is in the audit log, with no value.
3. **Given** the store fails part-way, **Then** the client is deleted
   last: a grant never outlives the record of it being forgotten
   while its client is said to be gone.

### Edge Cases

- A consent begun before the client was forgotten ends with nothing
  stored (as today: no client is stored any more).
- A client replaced while a feature is connected: there is no replace.
  Save is only offered when no client is stored.
- A person removed and added again: the key is a digest of the
  person's name, as a grant's is; nothing of this spec changes it.
- An install that stored a client under a feature before this change:
  it is neither read nor listed (ADR 0043 d30); the person types it
  once more.

## Requirements

### Functional Requirements

- **FR-001**: a person's client at an authority is kept once: its
  place in the secret store is named by the authority and a digest of
  the person, never by a feature. It can't be the place of any
  feature's credential.
- **FR-002**: a feature's grant (its refresh token, its access token
  in memory, its scopes, its consent) stays its own, as ADR 0045 d6
  says. Connecting one feature connects no other.
- **FR-003**: a connect card's state is: no client (the person has
  none at the feature's authority), a client and not connected,
  connected. Save stores the person's client at that authority.
- **FR-004**: Forget the client disconnects every feature of the
  registry whose grant is at that authority, for that person (each
  revoked at the authority if it answers, each audited before it is
  done, by owner and feature), then deletes the client. The card says
  so beside the button, in the core's words. Disconnect touches one
  feature and never the client.
- **FR-005**: the core names no feature for it: it walks the registry.
  A feature's declaration doesn't change.
- **FR-006**: no client secret, token or code is logged, audited,
  drawn or returned, as before.
- **FR-007**: tests: kernel tests for US1 and US2 with two test
  features at one authority and one at another; the conformance walk
  untouched; the stack's household group connects its second and
  third Google features without typing a client again.
- **FR-008**: documents: ADR 0045 d7, the 037 contracts, `AGENTS.md`,
  the architecture document; the connect card's screenshots.

### Key Entities

- **A person's client**: an id and a secret at one authority, for one
  person. In the secret store only.
- **A grant**: one person's, for one feature. Unchanged.

## Out of scope

One consent for several features; a grant that widens; a client for
the whole install; replacing a client in place; any migration.

## Success Criteria

### Measurable Outcomes

- **SC-001**: a person with a client stored connects another feature
  at the same authority with one press and one consent, typing nothing.
- **SC-002**: connecting a feature lets no other feature's call run.
- **SC-003**: after Forget the client, no call of any feature at that
  authority runs for that person until they connect again.
- **SC-004**: no secret value appears in the audit log, a card or a
  log in any of it.

## Assumptions

- One OAuth client may ask Google for different scopes in separate
  consents and hold a refresh token for each; this is ordinary OAuth,
  and Google's limit on live refresh tokens for one client and
  account is far above the number of features.
- The APIs of every feature a person connects are enabled in the one
  Cloud project their client belongs to; the operator's doing, as
  before.
