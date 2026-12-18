# Spec: Google setup is said where the person is, with the pages to open

- **Feature**: 096-google-setup-instructions
- **Date**: 2026-12-18
- **Input**: "Google setup needs better instructions. These should be
  baked into the feature itself with links where relevant."
- **Decision**: ADR 0092 (an authority declares how a client is made
  there and a feature what it needs turned on; the connect card says
  both and opens the authority's pages on the person's press; the
  gateway reaches none of them)
- **Builds on**: specs/039 (the grant and the connect card), specs/042
  (one client a person), specs/090 (a card opens an outside address
  only on a press), ADR 0045

## Why

Connecting a Google feature takes a client made by hand in Google's
Cloud console, and sesh says almost nothing of how. The README has
three sentences. The connect card says "ask whoever runs sesh for you
for its id and its secret" and shows a form. Nobody is told which page
at Google makes the client, which boxes matter there, the one address
that must be pasted (the card never shows it), what must be turned on,
or what to do when Google answers with an error page of its own. A
person who gets one thing wrong meets `redirect_uri_mismatch` at
Google, or a call refused days later, with nothing in sesh that says
what to fix.

Google has a quick setup page that makes the client in one step, for
the account that is signed in. sesh doesn't mention it.

## Who is where

| Step | Where the person is | What they need there |
| --- | --- | --- |
| The operator grants an agent a Google feature and prints the link | a terminal | what the page behind the link does |
| No client yet | the connect card (in the chat, or as their own page) | the page at Google, what to do on it, the address to paste, then the id and secret |
| A client, not connected | the connect card | which account to sign in with, to allow everything, and what Google's error pages mean |
| Google sent them back | the gateway's plain page | why nothing was connected and what to do |
| Connected, a call refused | the chat, then the connect card | what in the client's project to put right, with the pages |

## User Scenarios & Testing

### User Story 1 - Making the client from the card (Priority: P1)

RJ runs sesh for himself. His agent needs his calendar, and the
connect card appears. It says a client of his own is needed, lists
the steps, shows the address to paste and has a button that opens
Google's setup page in a tab of its own. He follows the steps there,
comes back to the card, types the id and the secret and saves.

**Independent Test**: draw the connect card with no client for a
feature whose authority declares a setup: it shows the steps, the
redirect address of this install and a button whose press answers
with the authority's setup page.

**Acceptance Scenarios**:

1. **Given** no client is stored, **When** the card is drawn, **Then**
   it lists the authority's steps in order, shows this install's
   redirect address exactly as the consent will send it, and offers
   the button that opens the page where the client is made.
2. **Given** the button is pressed, **Then** the press is audited by
   owner and feature, the answer carries the authority's fixed
   address, and the page opens in a tab of its own, the card staying
   where it is (framed in the chat or as the person's own page).
3. **Given** the install's address is one the authority won't take as
   a redirect address, **Then** the card says so before any step, and
   says what the operator sets.
4. **Given** an authority that declares no setup, **Then** the card is
   as it was: a note and the form.

### User Story 2 - Connecting, and Google's own error pages (Priority: P1)

With the client saved, the card says to sign in with the account the
client was made with and to allow everything listed. If Google shows
an error in place of its question, a section of the card names each
error as Google does and says what puts it right, with the redirect
address and buttons for the client's page and for turning the
feature's services on.

**Acceptance Scenarios**:

1. **Given** a client and no grant, **Then** the card names the errors
   the authority declares, each with its fix, and shows the redirect
   address again.
2. **Given** the person says no at Google, **Then** the page they come
   back to says they didn't allow it, and nothing is stored.
3. **Given** the authority refuses the client's secret when the code
   is exchanged, **Then** the page says the secret is wrong and to
   forget the client and type both again; a code it refuses says to
   press Connect again.
4. **Given** an `error` the authority doesn't declare, **Then** the
   page's words are the general ones, and the value is in no page, log
   or audit row.

### User Story 3 - A call refused after connecting (Priority: P2)

The calendar is connected, but the client's project never had the
Calendar services turned on. The agent's first call is refused. What
the agent is told names the service as the person knows it and says
their connect page tells what to check. The connect card, connected,
has a section for exactly this, with the two usual causes and the
button for each.

**Acceptance Scenarios**:

1. **Given** a service answers 401 or 403 to a call with the grant,
   **Then** the refusal's words say where the fix is told, for a
   feature whose authority declares a setup, and are unchanged for one
   that doesn't.
2. **Given** a connected card, **Then** it lists what a refused call
   usually means at this authority and offers the pages that fix it.

### User Story 4 - The operator's side (Priority: P3)

`sesh card google_calendar connect rj` prints the link and one line
saying the page walks the person through making their client and
connecting. The README's Google section says the same in a few lines
and no longer tries to be the instructions.

### Edge Cases

- A feature that names nothing to turn on: no such button.
- The operator moved the authority (a test stack's fake): its rule for
  redirect addresses isn't applied.
- The gateway doesn't know its own address: the card says so and shows
  no address; Connect is refused as before, now saying what to set.
- Hostile text in the install's address (an operator's setting): it is
  drawn as outside text through the one escape, never as words, a
  label, a button or a link.

## Requirements

- **FR-001** An authority may declare a setup: its name, the page
  where a client is made, the steps there, what it calls the box the
  redirect address goes in, what a client made another way must be,
  the page listing a person's clients, the page that turns services
  on, the errors its consent page shows with a fix for each, what a
  refused call usually means, what it sends back in place of a code,
  and what it takes as a redirect address. Google's is declared in
  `core/seams/oauth.rs`, the only module holding those addresses.
- **FR-002** A feature's grant names what must be turned on for it in
  the project of the person's client, by the authority's own ids. Each
  Google feature names its own (its MCP service and its product API,
  and Drive's where it asks Drive), held where its host is held.
- **FR-003** The connect card, with no client and a setup: the steps,
  this install's redirect address under the authority's name for its
  box, a button that opens the setup page, the form, and a closed
  section for a client made another way with the button that turns
  the feature's services on.
- **FR-004** The connect card, with a client: which account and to
  allow everything; a closed section naming each declared error and
  its fix, the redirect address, and buttons for the clients page and
  for turning services on.
- **FR-005** The connect card, connected: a closed section saying what
  a refused call usually means, with the same two buttons.
- **FR-006** A button that opens an authority's page is a button, not
  a link: its press goes to the card's handler, is audited by owner
  and feature, and is answered with an address that is the seam's
  constant (and, for turning on, the feature's declared ids). The
  card's script opens it in a tab of its own with no referrer and no
  opener, also when the card is the person's own page. Nothing typed,
  read or sent by an agent is ever part of such an address.
- **FR-007** The redirect address on the card is what the consent
  sends (`<approvals_base_url>/grant/back`), drawn as outside text.
  When the authority wouldn't take it, or the gateway has none, the
  card warns first and says what the operator sets.
- **FR-008** `/grant/back` reads `error` when no code came: a value
  the authority's setup declares gets its words; any other gets the
  general ones. The value is matched, never shown, logged or audited.
- **FR-009** A token request the authority refuses says which of
  three it was where the authority says: the client's secret
  (`invalid_client`), the redirect address (`redirect_uri_mismatch`)
  or the code. Each has its own words for the person; the refresh of a
  stored grant says the first too.
- **FR-010** A 401 or 403 from a service reached with a grant adds,
  for a feature whose authority declares a setup, where the fix is
  told and the command that prints that page's link.
- **FR-011** `POST /admin/cards/<feature>/connect` answers with a line
  saying what the page does; `sesh card` prints it. The CLI names no
  feature or card for it.
- **FR-012** The gateway reaches none of the setup's addresses. The
  component map holds the console's host as a marker of the OAuth
  seam's row.
- **FR-013** No secret, token, code, state or typed value is in any
  new word, button, address, log or audit row.
- **FR-014** Documents: the README's Google section, `AGENTS.md`, the
  ADR and its index row, `contracts/core.md`, the `create-feature`
  skill, this spec's contract for the card; the connect card's
  screenshots.

## Out of scope

Making the client for the person (Google has no API for it and no
dynamic registration); reaching the console; checking the client's
project from sesh; showing the connect card in the chat when a call is
refused (ADR 0092, alternatives); a `sesh doctor` check of the
redirect address; any other authority's setup.

## Success Criteria

- **SC-001** A person who has never seen Google's console can go from
  the card to a saved client using only what the card says and the
  page its button opens.
- **SC-002** Every error name the card lists is one Google's own
  documentation lists, with the fix that documentation gives.
- **SC-003** No address on the card or in a press's answer comes from
  anywhere but the seam's constants, the feature's declared ids and
  the operator's own setting.
- **SC-004** The conformance walk passes untouched.

## Assumptions

- Google's pages are as its documentation said on 2026-12-18
  (research.md). They were read, not driven: nobody has followed these
  steps with a real account for this spec.
- A client from Google's quick setup works only for the account that
  made it, so the person makes it themselves (or with the operator
  beside them); ADR 0045 d7's "the operator makes it" is amended by
  ADR 0092.
