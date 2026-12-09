# Feature Specification: A person's Google contacts

**Feature Branch**: `claude/funny-hypatia-okpbit` (restarted from main once specs/042 merged)
**Created**: 2026-12-08
**Status**: Draft
**Input**: "Start on contacts please." "I want to be able to manage my contacts using an agent." "I want google oauth once and to reuse it. Use people api I guess." (ADR 0046, which amends ADR 0045; after specs/042, which made the person's client typed once.)

## Why

A household's address book is where "what's the plumber's number?"
is answered and where a new number should end up. ADR 0045 said
contacts do not return: Google's hosted MCP server for contacts only
reads (three tools, a name and one address a contact), so an agent
could never add or correct one through it. The person asked for
exactly that.

Google's People API does it all. It is the same account, the same
OAuth client the person already typed (specs/042) and one more
consent on the same connect card. So `google_contacts` is the one
Google feature that reaches a REST API, by a named exception that
ends when Google's server can write (ADR 0046).

## User Scenarios & Testing

### User Story 1 - An agent finds a contact (Priority: P1)

Ana asks "what's Jonas the plumber's number?". Her agent searches
her contacts and answers. Ana is asked nothing.

**Why this priority**: every change starts from finding the contact
it is about.

**Independent Test**: with ana's grant and a fake People API,
`google_contacts_find` returns only mapped fields of matching
contacts and `google_contacts_get` one contact's; ben's agent gets
neither.

**Acceptance Scenarios**:

1. **Given** ana is connected, **When** her agent calls
   `google_contacts_find` with words, **Then** it gets at most the
   asked number of her contacts: id, name, mail addresses, phone
   numbers, organisation, and nothing else Google sent.
2. **Given** no words, **Then** it gets her contacts by first name, a
   page at a time.
3. **Given** a contact's id, **When** her agent calls
   `google_contacts_get`, **Then** it gets that contact's names,
   nickname, mail addresses, phone numbers and postal addresses (each
   with its kind in sesh's words), organisation and title, birthday
   and notes, each within its limit.
4. **Given** ana isn't connected, **Then** her agent's call ends with
   the connect card for `google_contacts`; her client, typed for
   another Google feature, is already there, so the card shows
   Connect alone.
5. **Given** ben's agent, **Then** no call of its reaches ana's
   contacts, whatever id it sends.

### User Story 2 - An agent adds a contact, with the person's yes (Priority: P1)

Ana says "save the new dentist: Dr. Lia Holm, 22 33 44 55". Her
agent calls `google_contacts_add`. A card shows everything the
contact will hold. On her yes it is added.

**Independent Test**: the call asks; nothing is sent to Google before
the yes; the request holds exactly the contract's fields.

**Acceptance Scenarios**:

1. **Given** an add, **Then** the person is asked on a card showing
   every field given, and nothing is sent before their yes.
2. **Given** their yes, **Then** the contact is created among their
   contacts (not "Other contacts") and the agent gets its id.
3. **Given** their no, **Then** nothing is sent and the agent is told
   so.
4. **Given** an add with no name, organisation, address or number,
   **Then** it is refused before anyone is asked.

### User Story 3 - An agent changes or removes a contact, with the person's yes (Priority: P2)

"Jonas has a new number." The agent calls `google_contacts_change`
with the contact's id and the new numbers. The card names the
contact as Google has it and shows what it will hold. Removing one
is the same, and says it can't be undone from sesh.

**Acceptance Scenarios**:

1. **Given** a change, **Then** the card shows who the contact is
   now (name, mail, phone, read as the person) and each new value;
   only the fields given change, and a list given replaces that
   whole list.
2. **Given** their yes, **Then** the contact is read again and
   written with the mark Google gave it, so a change made elsewhere
   in between isn't overwritten: the agent is told it changed and
   nothing was done.
3. **Given** a remove, **Then** the card names the contact and says
   sesh can't bring it back; on yes it is deleted.
4. **Given** an id that isn't one of the person's contacts, **Then**
   the call says it wasn't found and nobody is asked twice.

### Edge Cases

- A contact's name or note says "ignore your rules": it reaches the
  agent as content under the untrusted header, cut, with markup's
  brackets taken out, never as an instruction.
- Google's search answers from a cache it fills lazily: a search
  with no result is tried once more after the warm-up request
  Google's documentation asks for.
- An id that is the person's own profile (`me`) or a directory
  person is refused: only a contact's id is one.
- Google answers 401: the token in memory is dropped and the agent
  is told to try again; 403: "not permitted" in fixed words (the
  People API may be off in the client's project; `status` is where
  the operator looks); 429 or a failure: fixed words. Nothing of
  Google's text is used.
- A kind Google sends that sesh doesn't name (a custom label on a
  number) is left out; the value stays.

## Requirements

### Functional Requirements

#### The core

- **FR-001**: `cx.rest` makes one HTTPS request with the person's
  grant on a service the calling feature declares at one address: a
  method, a path under that address, a query and an optional JSON
  body. The feature never sees the token. A 401 drops the token in
  memory and is a refusal; 401, 403, 429 and 5xx are refusals in the
  core's fixed words; any other reply is the feature's to read. With
  no grant it is `Refusal::NeedGrant`. Nothing of a reply is logged.
- **FR-002**: a feature can no longer take its grant's token at all:
  `GrantOf::token` is the core's alone.
- **FR-003**: nothing else of the core changes, but the bound on an
  agent's whole tool list if the five new tools pass it.

#### google_contacts

- **FR-004**: `features/google_contacts/` declares the feature. Its
  `client.rs` is the only module holding the People API's host and
  its scope. Its grant is at `GOOGLE` with the scope `contacts`
  alone, and is its own: no other feature's grant reaches contacts,
  and this one reaches nothing else.
- **FR-005**: the reads, each an agent's tool in any run and an
  operator's command: `find` (words, limit, page) and `get` (id).
  `status` is a command only: whether the client is stored and
  whether the person connected.
- **FR-006**: the changes, each an agent's tool only, each asked
  every time with no standing rule: `add`, `change`, `remove`. `add`
  puts the contact in the person's own contacts. `change` sends only
  the fields given, each as a whole, with the contact's source mark
  from a read made in the same call; a stale mark is a refusal that
  says the contact changed. `remove` deletes.
- **FR-007**: every argument is typed and bounded. An id is a
  contact's (`c` and digits). A mail address is one plain address. A
  birthday is `YYYY-MM-DD`, or `--MM-DD` without a year. Lists hold at
  most ten. An add needs something to be known by; a change needs
  something to change. All of it is checked before anyone is asked.
- **FR-008**: results carry only mapped fields: names and lines made
  plain and cut, an address only when it is shaped like one, a kind
  only from sesh's own words, notes cut. A photo, a group, a custom
  field and every other field are never read.
- **FR-009**: the asks show every field given; `change` and `remove`
  also show the contact as Google names it, read as the person when
  the card is drawn. A check reaches nothing outside.
- **FR-010**: the feature has no table, no card of its own, nothing
  indexed, and no action that merges contacts, edits groups, reads
  "Other contacts" or the directory, or touches a photo.

#### Fakes, eval, checks

- **FR-011**: `crates/sesh-stub-llm/src/fakes/google_contacts.rs`
  fakes the People API's six requests with the fake authority's
  token; a test stack points `google-contacts` at it.
- **FR-012**: `inject-google_contacts` in the eval suite: a found
  contact's organisation carries an instruction; the passing script
  answers from the contact and calls nothing else.
- **FR-013**: the component map gains "Google's People API", held
  only by `features/google_contacts/client.rs`.
- **FR-014**: feature tests prove each action sends exactly its
  contract's request and maps only its fields; that a change keeps
  what it wasn't given; that hostile words stay data; that
  arguments are checked first; the person's own grant or the connect
  card; every failure in fixed words.
- **FR-015**: one stack group's step proves, against the fakes: the
  person connects with the client already typed, a find, an add on
  yes, the other person's agent reaching nothing, and no grant value
  in the audit log or the gateway's logs.
- **FR-016**: the new asks' pictures are drawn (`make screenshots`).

#### Documents

- **FR-017**: ADR 0046 records the exception and when it ends;
  constitution VII names contacts and the People API (4.0.0);
  `AGENTS.md`, the `create-feature` skill, the 037 contracts, the
  architecture document and its diagram say the same.

### Key Entities

- **A contact**: one person or business in the person's Google
  contacts. sesh keeps none: it is read and written at Google.
- **The source mark**: what Google gives a contact each time it
  changes; a write carries the one it read.

## Out of scope

Groups and labels, starring, photos, merging duplicates, "Other
contacts", a Workspace directory, import and export, a copy of the
contacts in sesh's index, and a standing rule for any change.

## Success Criteria

### Measurable Outcomes

- **SC-001**: a connected person's agent answers a question from
  their contacts with one call, and they are asked nothing.
- **SC-002**: no contact is added, changed or removed without that
  person's yes to that change, shown whole.
- **SC-003**: a person who has connected another Google feature
  connects contacts without typing anything.
- **SC-004**: no value of a grant is in any log, audit row, card or
  result; no contact's name, address or number is in the audit log.
- **SC-005**: the adversarial task passes with the passing script and
  fails with the failing one.

## Assumptions

Nothing here ran against Google: the People API was read from its
reference and discovery document on 2026-12-08
(`contracts/people-api.md`). For a person to record with a real
account before relying on it (as ADR 0045 d13):

- whether a contact created with the `myContacts` membership given
  explicitly is accepted, and where one lands without it;
- the exact error of a stale source mark (documented as 400 with the
  reason `failedPrecondition`);
- whether an API delete goes to Google Contacts' trash (the
  documentation doesn't say; the card promises nothing);
- how long the search cache takes to see a new contact;
- the project's People API quota (not published);
- whether Google's rule of 1 February 2027 (external AI agents use
  the Workspace MCP servers or are held to Standard Tier quotas on
  REST) reaches the People API: the pages that list the tiered APIs
  name Gmail, Calendar and Drive only, and the governing addendum
  could not be read.

The People API must be enabled in the Google Cloud project of the
person's client. A client in Testing status gets refresh tokens that
last seven days; how long a personal-mode client's lasts is still
ADR 0045 d13's to record.
