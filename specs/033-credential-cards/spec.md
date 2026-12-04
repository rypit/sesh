# Feature Specification: Credential cards in the chat

> **Amended by specs/035 (ADR 0041)**: `browser.logins()` returns the sites' host names (FR-018 and User Story 5's first scenario no longer hold that it returns nothing about them), never a login; the site login, task login, Google and "Your logins" cards are built from the one card model in `pages/card/`.

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-03

**Status**: Built

**Input**: User description: "We need credential cards!" Decided in conversation on 2026-12-03: a card for anything that goes into the secret store; the secret is typed in the card, in the chat. A key the whole install shares stays the operator's (mock-ups approved 2026-12-03).

**Numbering**: `main` holds up to `specs/032`, ADR 0038 and schema step 9 (checked 2026-12-03, no open pull requests). This feature is `specs/033`; its ADR is 0039.

## Context

When an agent needs something secret that isn't stored, the person in
the chat can do nothing about it today. The reply says the thing is
missing, and the operator runs a command that prints a one-time link.
Only a long task shows a card, and that card opens a form in another
tab.

What sesh keeps in the secret store, and who it belongs to:

| What | Whose | How it gets there today |
|---|---|---|
| A website login (name, password, optional one-time-code key) | One person | `sesh browser login <owner> <site>` prints a one-time form |
| A Google connection | One person | `sesh google connect <name>` prints a link to Google's consent page; nothing is typed into sesh |
| Google's app id and secret | The install | `sesh credential request google CLIENT_ID` (and `CLIENT_SECRET`) |
| A connector's own key | The install | `sesh credential request <connector> <NAME>`; no shipped connector needs one yet |

This feature puts each of these in front of the person, in the chat,
at the moment it is needed.

It reverses one earlier decision. ADR 0030 says a login is typed only
on sesh's own page in a new tab, never in a frame. Since ADR 0037 a
chat shows no frame but the gateway's, a previewed page can send
nothing out, and sesh's framed pages can be framed only by this
install's Open WebUI. On that footing the secret is typed in the card.

## User Scenarios & Testing *(mandatory)*

"The person" is always the agent's owner.

### User Story 1 - Give my agent a website login when it asks (Priority: P1)

The person asks their agent to check something behind a login. No
login is stored for that site. In the reply a card appears: "Add your
login for example.com?", with fields for the name, the
password and an optional one-time-code key, and Save. They fill it in
and say "try again"; the agent logs in.

**Why this priority**: it is the commonest missing secret, and the one
only the person has.

**Independent Test**: in the stack, a chat turn in which the agent
tries to log in to a site with no stored login gets a reply carrying
the gateway's card; a login saved through it is used by the agent's
next attempt; the value appears in no reply, log or audit row.

**Acceptance Scenarios**:

1. **Given** no login stored for a site, **When** the agent tries to
   log in during the person's chat turn, **Then** the reply carries one
   card naming that site, added by the gateway.
2. **Given** the card, **When** the person saves a login, **Then** it
   is stored for that person and that site only, the card says it was
   saved, and its fields are gone.
3. **Given** a saved login, **When** the agent tries again, **Then** it
   logs in, and the agent never sees the value.
4. **Given** a long task waiting for a login, **When** its message is
   shown, **Then** it carries the same card, and the task goes on once
   the login is saved.
5. **Given** the card on a phone-width screen, **When** it is shown,
   **Then** it fits with no sideways scrolling.

### User Story 2 - Connect Google from the chat (Priority: P1)

The agent is asked about mail or the calendar and the person's Google
account isn't connected, or the connection was withdrawn. The card
says so and has one button, Connect Google, which opens Google's own
consent page in a new tab. Nothing is typed into sesh.

**Why this priority**: mail, calendar, contacts and documents all wait
on it.

**Independent Test**: a turn that calls a Google connector for a person
with no connection carries the card; its button yields a consent link
for that person; after consent the same call works.

**Acceptance Scenarios**:

1. **Given** no Google connection, **When** the agent calls a Google
   connector in the person's chat turn, **Then** the reply carries a
   card with Connect Google.
2. **Given** the card, **When** the person uses the button, **Then**
   Google's consent page opens in a new tab, for that person.
3. **Given** the install has no Google app id and secret, **When** the
   card would be shown, **Then** it says Google isn't set up for this
   install yet, and offers no button.

### User Story 3 - A key the whole install shares (Priority: P2)

Google's app id and secret belong to the install, not to a person.
When they are missing, the Google card says so in plain words and
names the operator's command.

**Why this priority**: rare; no shipped connector needs one today, and
Google's app id and secret are set once.

**Independent Test**: with no Google app id and secret stored, the
Google card says Google isn't set up, with no field and no button.

**Acceptance Scenarios**:

1. **Given** no Google app id and secret, **When** the agent calls a
   Google connector in the person's chat turn, **Then** the card says
   Google isn't set up on this sesh and whom to ask.

### User Story 5 - See and forget what sesh keeps for me (Priority: P2)

The person asks their agent which logins it has. The reply carries a
card listing the sites sesh keeps a login for, and their Google
connection, by name only. Each has Replace and Forget (Disconnect for
Google); forgetting takes a second tap. The agent learns nothing of
the list.

**Independent Test**: after a login is saved on a card, the list
shows its site and no value; Forget removes it from the secret store
and the list, and is recorded; another person's site can't be named.

**Acceptance Scenarios**:

1. **Given** saved logins, **When** the agent calls `browser.logins()`
   in the person's chat turn, **Then** the reply carries the card and
   the call returns nothing about the logins.
2. **Given** the card, **When** the person forgets a site, **Then**
   the login is deleted from the secret store, recorded first.
3. **Given** the card, **When** the person taps Replace, **Then** the
   frame becomes that site's login card.
4. **Given** a login the site refused, **When** its card is shown,
   **Then** it also offers "Forget it".

### User Story 4 - A card can't be used to take a secret (Priority: P1)

Nothing an agent writes can put up a credential card, change what one
says, or learn what was typed into one.

**Why this priority**: it is the condition for typing a secret in the
chat at all.

**Independent Test**: the negative tests below.

**Acceptance Scenarios**:

1. **Given** a reply whose text or events ask for a card, **When** the
   relay passes it on, **Then** no card appears; only a refused call
   the gateway saw makes one.
2. **Given** a card, **When** it is read, **Then** every word on it is
   the gateway's, except the site's host name, shown as text and set
   apart.
3. **Given** a saved login, **When** any agent, log, audit row,
   notification or page is read, **Then** the value is in none of them.
4. **Given** a card's address, **When** another person, an agent's
   token, an expired grant or a used one tries it, **Then** nothing is
   stored and nothing is shown.
5. **Given** a card, **When** a site other than this install's Open
   WebUI frames it, **Then** the browser refuses.
6. **Given** an agent that asks for a login to a site, **When** the
   login is saved, **Then** the browser fills it only on that site, as
   now.

### Edge Cases

- **A scheduled run**: nobody is there; no card. The result says a
  login is missing, as now.
- **Several missing in one turn**: one card for each, at most three.
- **The same site asked for twice in a turn**: one card.
- **A login already stored but wrong**: the site refuses it; the card
  offers to replace it.
- **The card is left open**: after fifteen minutes it says it expired,
  and the next refused call makes a new one.
- **The secret store is down**: the card says nothing was saved.
- **A site name that isn't a host name**: refused before any card.
- **The card is never told what is stored**: it shows only that a
  login exists or doesn't.

## Requirements *(mandatory)*

### Functional Requirements

**When a card appears**

- **FR-001**: When a call in the owner's chat turn is refused because a
  secret is missing, the gateway MUST note what is missing and the
  relay MUST add one card for it to that turn's reply. Nothing else
  MUST be able to add one.
- **FR-002**: The kinds are: a website login, a Google connection, and
  a key the install shares. A new kind is code, never configuration.
- **FR-003**: A long task that waits for a login MUST carry the same
  card on its message, in place of today's card.
- **FR-004**: The agent's refused call MUST get a plain answer saying
  the person has been asked, and nothing about the card's address.

**The card**

- **FR-005**: The card MUST be a page of the gateway's made for a
  frame, opened by a grant bound to the person and to that one missing
  secret, lasting fifteen minutes, with its secret in the address
  fragment; no cookie, no stored state.
- **FR-006**: A website login's card MUST take a name, a password and
  an optional one-time-code key, and store them for that person and
  that site through the gateway's existing form handler. Its grant MUST
  work once.
- **FR-007**: A Google card MUST have no field and open nothing: it
  says how the connection stands and offers "Not now" (see FR-017).
- **FR-008**: Every word on a card MUST be the gateway's fixed text,
  except the site's host name, which is validated, escaped and set
  apart. No agent's text reaches a card.
- **FR-009**: The card MUST tell the chat its height and act on nothing
  the chat sends. Its fields MUST NOT be prefilled and MUST NOT show a
  stored value.
- **FR-010**: After a save the card MUST show only that it was saved.

- **FR-015**: A card that asks MUST offer a second action that
  declines it. Declining stores and removes nothing, ends the card,
  and is recorded before it takes effect.
- **FR-016**: The reply to the refused call MUST wait for the card, up
  to the approval wait, and then tell the agent, in the gateway's
  words, that the secret was provided (run the call again), declined
  (carry on without it), or not answered yet. The card MUST reach the
  chat at once, while that reply waits. A reply the client gave up on
  MUST NOT wait.

- **FR-017**: For Google the gateway MUST write its own line with the
  consent link into the reply's text, and the relay MUST remove every
  consent link from the messages an agent is sent.
- **FR-018**: `browser.logins()` MUST work only in the owner's chat
  turn, return nothing about what is stored, and make the gateway add
  the person's "Your logins" card, opened by a one-hour grant bound to
  that person and that page.
- **FR-019**: The card MUST list only that person's sites (and Google
  connection), by host name, with when and by whom each was saved, and
  never a value. Forget and Disconnect MUST take a second tap, be
  recorded before they take effect, and delete from the secret store.
  A site not in the person's own list MUST be refused.
- **FR-020**: The gateway MUST keep which sites have a stored login
  (`site_logins`, schema 10): a host name, when and by whom, never a
  login.

**Records and safety**

- **FR-011**: A save MUST be audited before it is made, as the
  person's, with the kind and the site's host and never a value.
- **FR-012**: No value typed into a card MUST reach an agent, a log,
  the audit log, a notification, a status or any reply. The gateway
  alone writes it to the secret store.
- **FR-013**: A card MUST be framed only by this install's Open WebUI
  (ADR 0037).
- **FR-014**: Every rule above MUST have a test, including the negative
  ones (constitution X).

### Key Entities

- **Missing secret**: what a refused call lacked: its kind, the person,
  and for a login the site's host. Kept for the turn only.
- **Credential grant**: a page grant bound to one missing secret.

## Success Criteria *(mandatory)*

- **SC-001**: A person gives their agent a login in under 30 seconds
  from seeing the card, without leaving the chat or asking the
  operator.
- **SC-002**: No value typed into a card appears anywhere but the
  secret store, in every place the tests read.
- **SC-003**: No card appears that the gateway didn't add.
- **SC-004**: The card is usable at 358 pixels wide.

## Assumptions

- **The secret is typed in the card** (decided 2026-12-03). ADR 0039
  records the change to ADR 0030 and what it rests on: ADR 0037's frame
  rules, and a card whose every word is the gateway's.
- **What remains exposed**: a frame shows no address bar, so a person
  can't check where a card comes from. They rely on the chat showing
  only sesh's frames.
- **A key the whole install shares is the operator's.** The card says
  what is missing and names the command; nobody sets it from a chat.
  Today that is only Google's app id and secret, shown on the Google
  card. A connector's own key gets no card of its own yet: no shipped
  connector needs one.
- **A card is in the reply, not under it.** Open WebUI draws a card
  above the reply's text, so sesh's words never say "below".
- **A long task's card doesn't show the task's title**: it is the
  agent's text.
- **The agent carries on by itself** (asked for 2026-12-03). The
  refused call's reply waits for the card, as a gated call's reply
  waits for an approval (`approval_wait_secs`, 60 seconds). Saved in
  that time, the agent is told to run the call again. After it, the
  reply says the person hasn't answered, and they ask again once they
  have; a long task goes on by itself whenever the login is saved.
- **A card can be declined** (asked for 2026-12-03): "Not now", or
  "Keep the current one" on a refused login's card. A long task's card
  has "Cancel the task" instead.
- **Google's page opens from a link in the reply, not from the
  card** (found 2026-12-03). A tab or window opened from a card
  inherits the chat's sandbox, and Google's sign-in doesn't work in
  one. So the gateway writes its own line into the reply, "Connect
  Google", an ordinary link that opens a normal tab; the card says how
  things stand and offers "Not now". The link is a one-time consent
  link and is then in the chat's history, so the relay removes every
  such link from what an agent is sent.
- **Forgetting from the chat** (chosen 2026-12-03, mock-ups A and B):
  a "Your logins" card, and "Forget it" on a refused login's card.
- **A login stored before this feature isn't listed** until it is
  saved again: the secret store keeps logins under a hash and can't
  say which sites it holds.
- **The operator's commands stay** (`sesh browser login`, `sesh google
  connect`, `sesh credential request`).
