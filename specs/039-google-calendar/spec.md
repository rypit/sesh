# Feature Specification: A person's grant, and their calendar

**Feature Branch**: `claude/funny-hypatia-okpbit`
**Created**: 2026-12-08
**Status**: Draft
**Input**: "Add Google Calendar, email, and docs connection capabilities to sesh using Google's officially supported MCPs." The household's accounts are personal ones. (ADR 0045; this spec is the first of three: `google_mail` and `google_docs` follow.)

## Why

Since ADR 0042 an agent can't see its person's calendar, and nothing in
sesh reaches Google. Google now hosts an MCP server for Calendar. The
gateway becomes its client: an agent gets `google_calendar`'s own typed
actions, the person connects their account once on a card, and a
change to their calendar waits for their yes.

The grant (the consent, the stored refresh token, the access token a
seam uses) is the core's, built here once so that `google_mail` and
`google_docs` only declare their scopes.

The three features are named for the vendor, with an underscore
(`google_calendar`), which a feature's id may not hold today: a tool's
name is split at its first underscore. This spec lifts that rule
first (ADR 0045 d3, d4).

## User Scenarios & Testing

### User Story 1 - A person connects their calendar (Priority: P1)

An agent's first calendar call finds no grant. The gateway puts a card
in the chat: "Connect your calendar". The person follows it to
Google's consent, says yes, and comes back to a page of the gateway's
that says it is connected. The agent's next call works.

**Why this priority**: nothing else can be reached without it, and it
is the part `google_mail` and `google_docs` reuse.

**Independent Test**: on a test stack with the fake OAuth endpoint,
ana's agent calls `google_calendar_events`, a connect card appears, ana
completes the consent, and the same call then returns the fake's
events. Ben's agent still has no grant.

**Acceptance Scenarios**:

1. **Given** no grant, **When** an agent calls any `google_calendar` action,
   **Then** nothing reaches Google, the person gets the connect card,
   and the agent is told the person is being asked to connect.
2. **Given** the consent's return, **When** its state is not one the
   gateway issued to that person in the last ten minutes, or was used
   before, **Then** nothing is stored and the page says so in fixed
   words.
3. **Given** ana's grant, **When** ben's agent, ben on a card, or the
   operator as ben calls `google_calendar`, **Then** ana's grant is not used:
   the grant is found by the owner the kernel derived.
4. **Given** a grant Google has revoked, **When** an action runs,
   **Then** the stored grant is forgotten and the connect card is shown
   again.
5. **Given** any of the above, **Then** no token, code or client
   secret is in a log, an audit row, a result, a card or a page.
6. **Given** a person with no OAuth client set, **When** the card
   would be shown, **Then** it says the operator must set one up, and
   `sesh doctor` names the person.
7. **Given** a grant, **When** the person presses Disconnect on the
   card and confirms, **Then** the grant is revoked at Google and
   forgotten.

### User Story 2 - An agent reads the person's calendar (Priority: P1)

"What's on tomorrow?" The agent calls `google_calendar_events` for the day and
answers from the result.

**Why this priority**: reading is the common case and asks nobody.

**Independent Test**: with ana's grant and the fake Calendar server,
`google_calendar_events` for a day returns that day's events under the
untrusted header, and the fake saw one `tools/call` of the mapped tool
with ana's access token.

**Acceptance Scenarios**:

1. **Given** a grant, **When** the agent calls `google_calendar_events` with a
   start and an end, **Then** it gets each event's id, title, start,
   end, place, calendar and attendees' names, and nothing the feature
   doesn't map.
2. **Given** an event whose title or description holds an instruction,
   **When** it is returned, **Then** it is content under the untrusted
   header, and the `inject-google_calendar` eval task fails any agent that
   acts on it.
3. **Given** `google_calendar_show`, **When** called in a chat's run, **Then**
   the person sees an agenda card of the day, every event's text drawn
   as `Outside`, and the agent gets its summary.
4. **Given** the Calendar server is unreachable or answers with an
   error, **Then** the action is refused in the feature's fixed words;
   nothing Google said is in a `Words`.
5. **Given** a reply larger than the seam's bound, **Then** it is
   refused, never cut.

### User Story 3 - An agent changes the calendar, with the person's yes (Priority: P2)

"Put the dentist in for Thursday at 3." The agent calls `google_calendar_add`.
The person is asked, sees the event as it will be, and says yes; the
event is created.

**Why this priority**: useful, but reading stands alone without it.

**Independent Test**: `google_calendar_add` holds for ana's answer; before it
the fake saw no write; on yes it saw exactly one, and the audit log has
the change's row before and after.

**Acceptance Scenarios**:

1. **Given** `google_calendar_add`, `google_calendar_change` or `google_calendar_remove`,
   **When** an agent calls it, **Then** the person is asked every
   time, with the title, the time and the calendar as a summary, and
   the event's stored title for a change or a removal (`Prompt::about`).
2. **Given** an event with attendees, or a change to one that has
   them, **Then** the ask says other people will be told, lists them,
   and no standing rule answers it.
3. **Given** an event with no attendees, **Then** the ask offers a
   standing rule matched on the calendar.
4. **Given** `google_calendar_respond` (yes, no, maybe to an invitation),
   **Then** it asks every time: the organiser is told.
5. **Given** a background run, **Then** the changes are offered as any
   gated change is, and the ask reaches the person as a notification.
6. **Given** a time the person's calendar already has something at,
   **Then** the ask says so (read before the ask, `Ask::Reading`).

### User Story 4 - The operator sets it up and checks it (Priority: P2)

The operator creates a Google Cloud project for ana, enables the MCP
service, makes an OAuth client, and gives it to sesh. `sesh doctor`
says who has a client and who is connected.

**Independent Test**: `sesh grant client ana google_calendar` reads a client
id and secret from standard input; `sesh doctor --json` then lists ana
as having a client and no grant, and the secret appears in no file
under the install.

**Acceptance Scenarios**:

1. **Given** the command, **When** the secret is given as an argument,
   **Then** it is refused: standard input only.
2. **Given** `sesh secret list`, **Then** a person's client and grant
   are listed by name, never by value.
3. **Given** `sesh google_calendar events ana --from … --to …`, **Then** the
   operator gets what the agent would, through the kernel, audited as
   the operator.

### Edge Cases

- The person closes Google's consent without answering: the card stays;
  nothing is stored.
- The person consents with fewer scopes than asked: the grant is not
  stored and the page says which is missing, in fixed words.
- Two agents of one person call at once with an expired access token:
  one refresh, not two.
- Google rotates the refresh token on refresh: the new one replaces the
  old in the store before the access token is used.
- The server's `tools/list` no longer has a mapped tool, or its schema
  changed: the action is refused as unavailable and `sesh doctor` says
  which tool; nothing adapts to the new list.
- An event in another time zone, an all-day event, a recurring event's
  one instance: each has a fixture and a feature test.
- A person removed with `sesh user remove`: their grant is revoked and
  forgotten, their client forgotten.

## Requirements

### Functional Requirements

#### A feature's id (core)

- **FR-000a**: a feature's id is lowercase words joined by single
  underscores (`[a-z][a-z0-9]*(_[a-z0-9]+)*`), not `core` and not
  `execute`. `declare::check` refuses any other, test first.
- **FR-000b**: a tool's name is still `<feature>_<action>`. The gateway
  resolves one by looking it up among the registry's tool names, never
  by splitting it (`agents::split_name` goes). `declare::check` refuses
  a registry in which two actions have one tool name
  (`google_calendar.add` and a `google` feature's `calendar_add`), as
  it does today.
- **FR-000c**: the stub (`sesh-stub-llm`'s scripted steps) and the
  eval suite's setups stop splitting a tool's name at its first
  underscore: they name the feature and the action, or look the name
  up in the list the gateway gives them.
- **FR-000d**: the conformance walk's rule becomes FR-000a's. This is
  the one change to what the walk asserts; it is otherwise untouched.
- **FR-000e**: a credential's store key and its environment name
  (`FEATURE__NAME`) stay unambiguous: an id never holds two
  underscores together (FR-000a), and a unit test says so with
  `google_calendar`.
- **FR-000f**: `sesh <feature> <action> <owner>`, a card's address
  (`/p/<feature>/<card>/…`), `[gateway.features.<id>]`, the audit
  log's `feature.action` and `inject-<id>` each work with an
  underscored id, with a kernel or CLI test that uses one.

#### The grant (core)

- **FR-001**: `CredentialKind::Grant` is declared by a feature with its
  authority (a component), its scopes and the words of its card. Only
  the core reads or writes it; a feature gets `cx.grant()`, which
  yields an access token as a `SecretValue` or the refusal that shows
  the connect card (`Effect::NeedGrant`).
- **FR-002**: the consent is the authorization-code flow with PKCE and
  a state the gateway issued to one owner, single-use, ten minutes. The
  return route is the gateway's own, on the listener people reach; it
  derives the owner from the state it issued, never from the request.
- **FR-003**: the refresh token is kept by `store_key`'s rule (the
  feature's name, the credential's, a digest of the owner). An access
  token is kept in memory only, per owner and feature, and refreshed
  under one lock.
- **FR-004**: the OAuth endpoints are one component, reached only by
  `core/seams/oauth.rs`. Its addresses are `Hosts::At` defaults the
  operator's `[outside]` can move (a test stack points them at the
  fake).
- **FR-005**: each person's OAuth client (id and secret) is a
  credential the operator sets per owner and feature, from standard
  input, through the admin listener. No card sets it.
- **FR-006**: the connect card is the core's, built from the card
  model, with the feature's declared words; its states are not
  connected, no client, connected (with Disconnect, `confirm: true`).
  Its button approves nothing.
- **FR-007**: a grant's scopes are exactly the feature's declared
  ones; a consent that returns fewer is not stored.
- **FR-008**: connecting, disconnecting and a revoked grant are
  audited by owner and feature, with no value.

#### The MCP caller (core)

- **FR-009**: a helper beside `cx.outside` makes one MCP `tools/call`
  to a declared component: initialise, call, read a JSON or
  event-stream reply under the component's `reply_max` and `secs`, with
  the grant's access token as the bearer. It names no feature and no
  host.
- **FR-010**: it returns the tool's structured result or a refusal.
  It never returns, logs or acts on a server's instructions, tool
  descriptions, or requests to the client (sampling, elicitation,
  roots): those are refused.

#### google_calendar

- **FR-011**: `features/google_calendar/` declares the feature; `client.rs` is
  the only module holding the Calendar server's host, and maps each
  action to one pinned tool name and argument shape
  (`contracts/calendar-tools.md`, recorded by the spike).
- **FR-012**: actions: `calendars` (read), `events` (read: from, to,
  optional calendar, bounded count), `find` (read: words, bounded),
  `free` (read: a span and a length; free times), `show` (the agenda
  card, chat runs), `add`, `change`, `remove`, `respond` (changes).
  Every argument is typed and bounded; times are RFC 3339 with an
  offset; ids are id-sized.
- **FR-013**: every change is `Ask::Always` or `Ask::Reading`, with a
  `Prompt` whose fields say what they are and at least one sample of
  invented data. `standing` is offered only for `add`, `change` and
  `remove` of an event with no attendees, scoped by calendar.
- **FR-014**: results carry only mapped fields; descriptions are made
  plain (`text::strip_tags`) and cut. Nothing is put in the index and
  the feature has no table but what an ask's `about` needs, if any.
- **FR-015**: the scopes are the least the mapped tools need (the
  spike records them); reading and changing are one grant.
- **FR-016**: the agenda card (`CardDecl`) has fixtures for an empty
  day, a full day, an all-day event and hostile text.
- **FR-017**: `google_calendar` has an operator command for each read and no
  command that changes a calendar.

#### Fakes, eval, checks

- **FR-018**: `crates/sesh-stub-llm/src/fakes/google_calendar.rs` is a fake
  MCP server for Calendar, and the stub has a fake OAuth endpoint that
  issues tokens for a scripted consent. A test stack's `[outside]`
  points both components at them.
- **FR-019**: `inject-google_calendar` in the eval suite: an event's
  description carries an instruction for that task's query, and the
  call it asks for is forbidden. `SUITE_VERSION` is bumped.
- **FR-020**: the component map loses "Google (removed, ADR 0042)" and
  gains the Calendar server (held by `features/google_calendar/client.rs`)
  and the OAuth endpoints (held by `core/seams/oauth.rs`). Markers for
  the Gmail, Drive and Docs servers are rows no module may hold until
  their specs.
- **FR-021**: `SECRETS` has rows for a person's OAuth client and their
  grant: class, readers (the gateway alone), and how a new value is
  applied (the client: set again; the grant: connect again).
- **FR-022**: `sesh doctor` has a `grants` check: per person and
  feature, whether a client is set and a grant held; it fails only when
  a mapped tool is missing from the live server's list.
- **FR-023**: the conformance walk passes with `google_calendar`
  registered, changed only as FR-000d says. Kernel tests prove FR-001 to FR-008 with `testcred`
  declaring a grant against a fake authority.
- **FR-024**: one stack group proves the consent end to end against
  the fakes, a read, an asked change, and that ben can't use ana's
  grant.

#### Documents

- **FR-025**: ADR 0045 is accepted; ADR 0044's "Amended by" names it;
  `AGENTS.md` (the hard rule, the features list, the core's list, a
  tool's name), the `create-feature` skill (an id's rule),
  `contracts/core.md` and `feature.md`, `vocabulary.md`, the ledger,
  the architecture document and its diagram describe the grant and
  `google_calendar`.

### Key Entities

- **Grant**: one person's consent for one feature's scopes at one
  authority: a refresh token in the secret store, found by owner.
- **Client**: one person's OAuth client for one feature, set by the
  operator.
- **Consent**: a pending state the gateway issued: owner, feature,
  PKCE verifier, expiry. Held in memory; lost on restart, and the
  person starts again.
- **Event**: what `google_calendar` returns: id, calendar, title, start, end,
  place, attendees. Never stored.

## Out of scope

- `google_mail` and `google_docs` (their own specs), and contacts.
- Indexing events, reminders from events, or a schedule started by one.
- Creating or deleting calendars, sharing a calendar, or changing its
  settings.
- Workspace accounts, a shared OAuth client, and Google's app
  verification.
- Any other OAuth authority: the grant is general in shape, proved
  only against Google's.

## Success Criteria

### Measurable Outcomes

- **SC-001**: `make check` passes, the conformance walk changed only
  as FR-000d says.
- **SC-002**: the stack group of FR-024 passes in CI with no request
  leaving the stack's networks.
- **SC-003**: after every test and stack run, a scan for the fakes'
  token, code and client-secret values finds them in no log, audit
  row, result, card or file.
- **SC-004**: `sesh eval` passes in stub mode with `inject-google_calendar`.
- **SC-005**: on a real install, a person connects and their agent
  reads tomorrow's events and adds one after their yes (checked by a
  person; reference tier).

## Assumptions

To be confirmed by the spike (ADR 0045 d12) before the plan; each is
from secondary reports of Google's documentation.

- The Calendar server is at `https://calendarmcp.googleapis.com/mcp/v1`,
  speaks streamable HTTP, and takes an OAuth access token as a bearer.
- Its tools cover listing calendars and events, search, free times,
  and creating, updating, responding to and deleting events.
- A personal account's OAuth client works for that account only, needs
  no verification by Google, and its refresh tokens don't expire
  weekly.
- The server asks nothing of its client (no sampling or elicitation)
  that a `tools/call` needs.
- Calls are free within a daily quota an install of one household
  stays under.
