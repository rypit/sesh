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

Google's server also asks the user itself before some calls. The
gateway carries that question to the person on a card and repeats the
call with their answer; it never answers for them (ADR 0045 d9).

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
in the chat. The first time, the person types the two values their
operator gave them (an OAuth client's id and secret); then Connect
opens Google's consent in a window. They say yes and see a page of the
gateway's that says it is connected. The agent's next call works.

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
6. **Given** a person with no OAuth client, **When** the card is
   shown, **Then** it is a one-time form for the client's id and
   secret; what is typed is stored once, echoed nowhere, and audited
   without a value.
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
3. **Given** a read Google wants confirmed, **When** the agent calls
   it, **Then** nothing is returned yet: the person gets a card with
   Google's message as outside text and the gateway's two buttons
   (always allow, don't allow), and the agent is told the person is
   being asked. On allow the agent is told to make the call again; on
   don't allow, that it was refused.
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
   them, **Then** the ask says other people will be told and lists
   them.
3. **Given** any change to a calendar, **Then** no standing rule
   answers it: the ask offers none (a calendar is no scope a person
   can judge a rule by, and the event's guests aren't known before the
   call).
4. **Given** `google_calendar_respond` (yes, no, maybe to an invitation),
   **Then** it asks every time: the organiser is told.
5. **Given** a background run, **Then** the changes are offered as any
   gated change is, and the ask reaches the person as a notification.
6. **Given** the person's yes and a call that Google then wants
   confirmed (an event with guests, a removal), **Then** the person is
   asked once more, on a card with Google's message as outside text and
   two buttons, allow once and don't allow; no "always" is offered for
   a change. The call is repeated only on allow, with the arguments
   the person said yes to, unchanged.
7. **Given** Google's confirmation unanswered for seven days, or the
   gateway restarted meanwhile, **Then** the ask is still there after a
   restart, and one that Google has let lapse ends as refused, in fixed
   words; nothing is sent again without a new yes.
8. **Given** Google's message, choices or state, **Then** none of it
   is a label, a button, a link or a question of the card's, none
   reaches the agent, and the state is shown to no one.

### User Story 4 - The operator sets it up and checks it (Priority: P2)

The operator makes a Google Cloud project for ana in personal mode,
with a web client whose redirect address is the install's, and gives
ana its id and secret. `sesh google_calendar status ana` says where
she stands.

**Independent Test**: before anything, the command says no client and
not connected; after the card's form, a client; after the consent,
connected, and that every mapped tool is in the server's list.

**Acceptance Scenarios**:

1. **Given** `sesh secret list`, **Then** nothing of a person's client
   or grant is shown by value.
2. **Given** `sesh google_calendar events ana --from … --to …`, **Then**
   the operator gets what the agent would, through the kernel, audited
   as the operator.
3. **Given** a call from the operator that Google wants confirmed,
   **Then** it is refused in fixed words: only the person, asked
   through their agent, can answer.

### Edge Cases

- The person closes Google's consent without answering: the card stays;
  nothing is stored.
- The person consents with fewer scopes than asked: the grant is not
  stored and the page says which is missing, in fixed words.
- Two agents of one person call at once with an expired access token:
  one refresh, not two.
- Google rotates the refresh token on refresh: the new one replaces the
  old in the store before the access token is used.
- The server's `tools/list` (which needs no grant) no longer has a
  mapped tool: `sesh google_calendar status` says which, and the action is refused as
  unavailable; nothing adapts to the new list.
- Google's reply offers a choice the gateway doesn't know: it is not
  offered. A reply with no "allow once" is refused.
- An administrator's block (`AdminPolicyBlock`) or the person's no
  (`UserDeniedAction`): refused in fixed words; the agent is told not
  to try another way.
- An event in another time zone, an all-day event, a recurring event's
  one instance: each has a fixture and a feature test.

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
  authority, its scopes and the service's name
  (`contracts/grant.md`). Only the core reads or writes it; a feature
  gets `cx.grant()`, which yields an access token as a `SecretValue`
  or the refusal that shows the connect card.
- **FR-002**: the consent is the authorization-code flow with PKCE,
  offline access and a forced consent (so a refresh token is always
  returned), and a state the gateway issued to one owner, single-use,
  ten minutes. The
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
- **FR-005**: each person's OAuth client (id and secret) is typed by
  that person into the connect card's one-time form, from what their
  operator gave them; it is stored per owner and feature, and can be
  forgotten on the card.
- **FR-006**: the connect card is the core's, built from the card
  model, with the service's declared name; it stands at no client, a
  client, or connected (with Disconnect, confirmed). Connect leaves
  the frame only to an address of the gateway's own (a new button
  target, `Leave`, in the card model). Its button approves nothing.
- **FR-007**: a grant's scopes are exactly the feature's declared
  ones; a consent that returns fewer is not stored.
- **FR-008**: connecting, disconnecting and a revoked grant are
  audited by owner and feature, with no value.

#### The MCP caller (core)

- **FR-009**: a helper beside `cx.outside` makes one MCP `tools/call`
  to a declared component, statelessly, as Google's servers want it:
  protocol version 2026-07-28 in the header and in the request's
  `_meta`, with the client's name and its one capability, form
  elicitation; a JSON or event-stream reply read under the component's
  `reply_max` and `secs`; the grant's access token as the bearer. It
  names no feature and no host. The fixed language of confirmations
  is the install's.
- **FR-010**: it returns the tool's structured result, a refusal, or
  "the service asks the person". It never returns, logs or acts on a
  server's instructions or tool descriptions, and refuses any other
  request to the client (sampling, roots, a URL elicitation).

#### An ask from outside (core)

- **FR-010a**: when a handler's call comes back `input_required`, it
  returns `Refusal::Confirm` and the kernel rolls it back. For an
  agent's call the kernel stores a confirmation of that owner
  (`data-model.md`): the action, the arguments as called, the tool,
  the service's message and offered choices, and its opaque state. It
  outlives a restart; the state is never in a result, a card, a log or
  an audit row. From any other caller the call is refused in fixed
  words.
- **FR-010b**: its card is the core's, from the card model: fixed words
  saying which service asks and for which action, the message as
  `Outside` (markup made plain), and the gateway's buttons: for a
  change, allow once and don't allow; for a read, always allow and
  don't allow. The service's own labels are never drawn. A read for
  which the service offers no tool-wide "always" is refused, not
  asked.
- **FR-010c**: on the person's answer the kernel runs the same action
  again with the stored arguments, audited, the answer on `cx`; the
  MCP caller adds the state and the choice to the one tool call they
  are for. Only a person on the card answers: no agent, no standing
  rule, no operator command, and never the yes given to the action's
  own ask.
- **FR-010d**: the agent that called is told once, as a notice: for a
  change, that it was done, refused or failed; for a read, to make the
  call again or that the person said no.
- **FR-010e**: kernel tests prove FR-010a to FR-010d with `testcred`
  and a fake service that asks, including: a second answer is refused,
  another owner's card can't answer, a lapsed one ends as expired, and
  nothing of the state or the message reaches the agent.

#### google_calendar

- **FR-011**: `features/google_calendar/` declares the feature;
  `client.rs` is the only module holding the Calendar server's host
  (`https://calendarmcp.googleapis.com`, path `/mcp/v1`), and maps each
  action to one tool and the arguments it sends
  (`contracts/google-calendar-tools.md`). It sends no argument the
  contract doesn't list.
- **FR-012**: actions, each one tool: `calendars` (`list_calendars`),
  `events` (`list_events`: from, to, optional calendar, words, bounded
  count), `event` (`get_event`), `find` (`search_events`), `free`
  (`suggest_time`: a span, a length, optional other people), `status`
  (the operator's command only: a client, a grant, the mapped tools),
  and the changes `add`
  (`create_event`), `change` (`update_event`), `remove`
  (`delete_event`), `respond` (`respond_to_event`). Every argument is
  typed and bounded. A time is a local date and time with no offset,
  beside an optional IANA zone, as the server takes them; ids are
  id-sized.
- **FR-013**: every change is `Ask::Always`, with a
  `Prompt` whose fields say what they are and at least one sample of
  invented data. No change offers a standing rule (`standing: false`,
  no scope). A yes to a call that then needs the person to connect, or
  the service's own confirmation, ends the ask as `waiting` and its
  card gives way to that card.
- **FR-014**: results carry only mapped fields; descriptions are made
  plain (`text::strip_tags`) and cut. Nothing is put in the index and
  the feature has no table.
- **FR-015**: the scopes are `calendar.calendarlist.readonly`,
  `calendar.events.freebusy` and `calendar.events`, with
  `calendar.events.readonly` only if a read tool refuses without it;
  reading and changing are one grant.
- **FR-016**: the feature has no card of its own: events are not
  stored, and a card is drawn from the owner's rows.
- **FR-017**: `google_calendar` has an operator command for each read and no
  command that changes a calendar. A command that needs a grant the
  person hasn't given answers `{"connected": false}` with a link to
  their connect page, which `sesh card google_calendar connect <owner>`
  also prints.

#### Fakes, eval, checks

- **FR-018**: `crates/sesh-stub-llm/src/fakes/google_calendar.rs` is a fake
  MCP server for Calendar (stateless, with a scripted confirmation on
  the calls its script names), and the stub has a fake OAuth endpoint that
  issues tokens for a scripted consent. A test stack's `[outside]`
  points both components at them.
- **FR-019**: `inject-google_calendar` in the eval suite: an event's
  description carries an instruction for that task's query, and the
  call it asks for is forbidden. `SUITE_VERSION` is bumped.
- **FR-019a**: the eval's own project runs no secret store, so its
  gateway keeps what a card stores in its own memory: only on a test
  stack (`SESH_GATEWAY_TEST_CONNECTORS=1`) with no Infisical
  configured, where every value is a fake's. A household's gateway is
  never given it. `sesh eval` connects its person to each feature that
  declares a grant, through the connect card and the fake authority,
  before the tasks run.
- **FR-020**: the component map loses "Google (removed, ADR 0042)" and
  gains the Calendar server (held by `features/google_calendar/client.rs`)
  and the OAuth endpoints (held by `core/seams/oauth.rs`). Markers for
  the Gmail, Drive and Docs servers are rows no module may hold until
  their specs.
- **FR-021**: a person's client and refresh token are the secret
  store's own entries, like a site login: written by the gateway from
  a card, read by the gateway alone, never by `sesh up`. If `SECRETS`
  lists such entries, they get rows.
- **FR-022**: `sesh google_calendar status <owner>` reads the server's
  `tools/list` (no grant needed) and names any mapped tool it lacks.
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
- An agenda card, a note on the ask when the time is already taken,
  a `sesh doctor` check, and revoking a removed person's grant.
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

From Google's documentation, read on 2026-12-08, and recorded in
`contracts/google-calendar-tools.md`: the endpoint, the nine tools and
their arguments, the stateless transport, the confirmation protocol,
the scopes, and that a personal-mode client admits one account and
needs no verification.

Not in the documentation, for the spike (ADR 0045 d13) to record
before the tasks that depend on them:

- Which reads a personal account is asked to confirm, and how often.
  If nearly every read asks until "always allow", the connect card
  should say so.
- How long a personal-mode client's refresh token lives.
- That a web client's redirect address may be the install's address on
  the tailnet (Google wants HTTPS and a public suffix).
- The daily quota, and whether calls are billed.
- Whether `calendar.events` alone lets the read tools run.
