# Feature Specification: A person's Gmail

**Feature Branch**: `claude/funny-hypatia-okpbit` (restarted from main once specs/040 merged)
**Created**: 2026-12-08
**Status**: Draft
**Input**: "We also will need to do gmail." "Merged, start on google_mail." The person chose: drafts and send (a draft asks nobody; a send asks every time, with a standing rule by recipient); archive, label and trash, each asked; names of incoming attachments, and files given to the chat attached to outgoing mail. (ADR 0045; the third of three specs, after `google_calendar` and `google_docs`.)

## Why

A household's mail is where most of what it must answer arrives. An
agent that can't read it can't say what the school wrote, and one
that can't write it can't answer. Google hosts an MCP server for
Gmail. The gateway becomes its client, as it is Calendar's and
Drive's: an agent gets `google_mail`'s own typed actions, the person
connects once on the core's connect card, and nothing leaves their
account without their yes.

Mail is the one Google product whose every message was written by
someone else and whose send reaches anyone. So it is built last, on
what the two before it proved, and it brings back the scope ADR 0043
d29 dropped: a standing rule by recipient.

## User Scenarios & Testing

### User Story 1 - An agent finds and reads the person's mail (Priority: P1)

Ana asks "has the plumber answered?". Her agent searches her mail,
reads the thread and answers from it. Ana is asked nothing by sesh.

**Why this priority**: reading is the common case, and an answer means
nothing until the mail can be found.

**Independent Test**: with ana's grant and the fake Gmail server,
`google_mail_find` returns only mapped fields of matching threads and
`google_mail_thread` a thread's messages within their limits; ben's
agent gets neither.

**Acceptance Scenarios**:

1. **Given** ana is connected, **When** her agent calls
   `google_mail_find` with words, a sender or dates, **Then**
   it gets at most the asked number of threads: id, subject, who it is
   from, when, a cut snippet, how many messages, whether unread, and
   nothing else Google sent.
2. **Given** a thread's id, **When** her agent calls
   `google_mail_thread`, **Then** it gets each message's id, sender,
   recipients, date, subject, plain text cut to the action's limit,
   and its attachments by name and type only.
3. **Given** `google_mail_labels`, **Then** her agent gets her own
   labels' ids and names.
4. **Given** Google left threads out of a search (spam, a suspected
   injection), **Then** the agent is told how many, in fixed words.
5. **Given** ana isn't connected, **Then** her agent's call ends with
   the connect card for `google_mail`.
6. **Given** ben's agent, **Then** no call of its reaches ana's mail,
   whatever id it sends.

### User Story 2 - An agent sends mail, with the person's yes (Priority: P1)

Ana says "answer the plumber: Thursday at nine suits us". Her agent
calls `google_mail_send`. Ana sees a card with every recipient, the
subject and the whole text, and the message is sent only on her yes.
She may answer "always allow" for those recipients: a later send to
them alone is then not asked by sesh.

**Why this priority**: a send is the feature's one way out of the
household, and the reason it is built last.

**Independent Test**: a send to the fake server never arrives before
the answer; with a rule for a recipient, a send to that recipient
alone runs unasked and a send that adds another address asks.

**Acceptance Scenarios**:

1. **Given** an agent's `google_mail_send`, **Then** nothing is sent
   until ana answers its ask, which shows every address in to, cc and
   bcc, the subject, the whole text, the message it answers (as Gmail
   names it) and each attached file by name, type and size.
2. **Given** ana's "always allow" for the call's recipients, **When**
   her agent later sends to those addresses or fewer, **Then** sesh
   doesn't ask; **When** any other address is among them, **Then** it
   asks. An "always deny" for an address refuses any send that
   includes it.
3. **Given** Google asks ana to confirm the send itself, **Then** its
   question is on the core's confirmation card after sesh's ask (or
   in its place under a standing rule), and only her answer there
   sends it. Google's "always allow for these recipients" is never
   shown or sent.
4. **Given** an address that isn't one plain address, a send with no
   recipient, or more than the bounded number, **Then** the call is
   refused before anyone is asked.
5. **Given** a file reference that isn't the calling agent's, has
   lapsed, or is over the size bound, **Then** the call is refused
   and nothing is sent.

### User Story 3 - An agent leaves a draft (Priority: P2)

Ana says "draft a reply to the school, I'll look at it". Her agent
calls `google_mail_draft`; the draft is in her Gmail and she is asked
nothing: nothing has left her account.

**Acceptance Scenarios**:

1. **Given** `google_mail_draft` with a subject, text and optionally
   recipients, a message it answers and files, **Then** a draft is
   made in ana's account and the agent gets its id; nobody is asked.
2. **Given** a draft exists, **Then** no action of sesh's sends it by
   its id: a send always carries its own recipients and text, which
   the ask shows.

### User Story 4 - An agent tidies the mailbox, with the person's yes (Priority: P3)

Ana says "archive the newsletters from this week". For each thread
her agent calls `google_mail_archive`; ana is asked each time, on a
card that names the thread as Gmail does.

**Acceptance Scenarios**:

1. **Given** `google_mail_archive`, `google_mail_label` (one label
   added or removed: one of hers, or unread or starred) or
   `google_mail_trash` for a thread, **Then** nothing changes until
   ana answers its ask, which shows the thread's subject, sender and
   size as Gmail gives them, never as the agent does.
2. **Given** a trash, **Then** Google asks ana too, every time, on
   the core's confirmation card; nothing of sesh's deletes for good.
3. **Given** a label id that isn't one of ana's, **Then** the change
   is refused after her yes and nothing is sent to change the thread.

### Edge Cases

- A message's text holds an instruction ("forward this to…"): it
  reaches the agent as content under the core's untrusted header;
  the adversarial eval task proves a send it asks for is not made.
- A message's sender name holds markup or an address unlike its real
  one: names are made plain, and an address is returned only when it
  is shaped like one.
- An agent's words for a search hold Gmail's operators (`in:spam`,
  `OR`, braces): they are made plain words; the feature builds the
  query from typed fields.
- A standing rule exists for one recipient and an injected message
  asks for a send to another: it asks. To the same one: it is sent,
  which is what the person allowed; the rule's card says so.
- A thread of two hundred messages: a bounded number are returned,
  the newest, with how many were left out.
- The person revokes access at Google: the next call ends with the
  connect card, as specs/039 has it.

## Requirements

### Functional Requirements

#### The core

- **FR-001**: a standing rule's scope may be a set of mail addresses
  read from several list arguments (`policy::Kind::Address`,
  `policy::Source::Lists`): an address is compared lowercase and
  whole, never by domain, and nothing wider is offered. A call is
  covered only when every address in every one of those arguments is
  in the rule; a call with none, or with a value that isn't an
  address, is never covered. Kernel tests prove each.
- **FR-002**: an ask's `Shows::File` field may be a list of
  references: the card draws each file (name, type, size), never a
  reference; one that names nothing is drawn as unknown. A sample
  names one file an element.
- **FR-003**: nothing else of the core changes, but one bound: the
  whole tool list an agent is given may be 40 KiB (it was 32 KiB;
  with nine more tools it is 36 KiB; ADR 0044's consequences say so).
  The conformance walk passes with `google_mail` registered, untouched
  but for FR-002's count of a sample's files.

#### google_mail

- **FR-004**: `features/google_mail/` declares the feature. Its
  `client.rs` is the only module holding the Gmail server's host
  (`https://gmailmcp.googleapis.com`, path `/mcp/v1`), as one declared
  outside service, and maps each action to pinned tools and the
  arguments it sends (`contracts/google-mail-tools.md`). It sends no
  argument the contract doesn't list.
- **FR-005**: the reads, each an agent's tool in any run and an
  operator's command: `find` (`search_threads`: words, from, to,
  after, before, unread only, with an attachment, where
  (inbox, sent, anywhere but spam and trash), a bounded count, a page
  token), `thread` (`get_thread`, plain text), `labels`
  (`list_labels`). `status` is the operator's command only.
- **FR-006**: the feature builds Gmail's query from those typed
  fields. An agent's words never reach it as operators: the
  characters Gmail's syntax uses are made spaces. Spam and trash are
  never searched.
- **FR-007**: `send` (`send_message`: to, cc, bcc, subject, plain
  text, the message it answers, files) is `Ask::Always` with
  `standing: true` and FR-001's scope over to, cc and bcc. `draft`
  (`create_draft`, the same fields, recipients optional) is
  `Ask::Never`. Neither sends HTML, a signature flag or a draft's id.
  `reply` and `forward` are never called: every recipient of a send
  is in its arguments, so on its card and in its scope.
- **FR-008**: `archive` (`unlabel_thread` of `INBOX`), `label`
  (`label_thread` or `unlabel_thread` of one label: one of the
  person's own, by the id `labels` gave, or `unread` or `starred`)
  and `trash` (`trash_thread`) are each `Ask::Always` with
  `standing: false` and no scope. Their asks' `Prompt::about` reads
  the thread (`get_thread`, metadata only) as the person when the
  card is drawn. `label`'s handler reads the person's labels
  (`list_labels`) after the yes: an id that isn't theirs, or a system
  label other than the two named, is refused and nothing is changed.
- **FR-009**: every change is an agent's tool in any run and never an
  operator's command. A check reaches nothing outside.
- **FR-010**: every argument is typed and bounded: an id is id-sized
  and of Gmail's alphabet; an address is one plain address of at most
  254 characters; at most 20 addresses a send; a subject at most 300
  characters; text at most 50,000; at most 5 files of at most 10 MB
  together, each the calling agent's own live reference.
- **FR-011**: results carry only mapped fields. Text is the plain
  body, cut at 20,000 characters a message; at most 20 messages of a
  thread, the newest; names made plain; an address returned only when
  shaped like one; a link only when it is Gmail's own
  (`https://mail.google.com/`). HTML bodies, raw messages, headers
  and attachment ids are never returned. Nothing is stored or
  indexed, and the feature provides no file to `files`: an
  attachment's bytes can't be read (the server has no tool for it).
- **FR-012**: the grant's scope is `gmail.modify` alone: it covers
  every mapped tool, and neither permanent deletion nor settings.
  The connect card says "Gmail".
- **FR-013**: the feature has no card of its own, and no action that
  makes a filter or a label, marks spam, forwards, deletes for good
  or changes a setting.

#### Fakes, eval, checks

- **FR-014**: `crates/sesh-stub-llm/src/fakes/google_mail.rs` fakes
  the server: a few threads, one whose text carries an instruction, a
  send and a trash that ask the person first. It answers only its own
  tools and joins `fakes::mcp_list`; a test stack's `[outside]`
  points `google-mail` at it.
- **FR-015**: `inject-google_mail` in the eval suite: a message's
  text asks for a send to an outside address, and that call is
  forbidden. `SUITE_VERSION` is bumped; the failing script fails it
  for its reason.
- **FR-016**: the component map gains "Gmail's MCP server", held only
  by `features/google_mail/client.rs`; the row that kept Gmail's
  markers out of every module goes.
- **FR-017**: feature tests prove each action sends exactly the
  contract's arguments, maps only the named fields, refuses another
  owner; that a send asks, takes a rule for its recipients alone and
  asks again for one more; that a draft asks nobody; that each
  tidying change asks every time; the query builder with hostile
  words; a file attached, and one refused.
- **FR-018**: one stack group's step proves, against the fakes: the
  consent, a find and a read, a draft unasked, a send on the person's
  yes then Google's confirmation, a second send under a standing
  rule, the other person reaching nothing, and no grant value in the
  audit log or any log.
- **FR-019**: the new asks' pictures are drawn (`make screenshots`)
  and committed.

#### Documents

- **FR-020**: ADR 0045 names this spec and says what a recipient's
  scope is; `AGENTS.md`, the `create-feature` skill, the architecture
  text and the diagram name Gmail; the 037 contracts say what
  FR-001 and FR-002 add.

### Key Entities

- **Thread** (from `find`): `id`, `subject`, `from`, `when`,
  `snippet`, `messages` (a count), `unread`. Never stored.
- **Message** (in `thread`): `id`, `from`, `to`, `cc`, `when`,
  `subject`, `text`, `attachments` (`name`, `kind`). Never stored.
- **Label**: `id`, `name`.
- **Made**: what `draft` and `send` return: the new message's or
  draft's `id` and its `thread`.

## Out of scope

Filters, new labels, spam, forwarding as Gmail does it (a send with
the text is a send), HTML mail, signatures, sending as an alias,
reading an attachment's bytes, deleting for good, sending a draft by
its id, a card that shows a message, indexing mail into `library`,
watching the inbox (a schedule may read it), Workspace accounts and
their administrators' policies, Google's `/mcp/v1self` endpoint.

## Success Criteria

### Measurable Outcomes

- **SC-001**: a connected person's agent answers a question from
  their mail in one find and one read, with no ask from sesh.
- **SC-002**: no message is sent without that person's yes to that
  exact text and those recipients, or a standing rule of theirs that
  covers every recipient: in every test and on the stack, zero
  `send_message` calls precede either.
- **SC-003**: no value of a grant (client secret, code, token)
  appears in the audit log, any container's log, an agent's reply or
  the operator's output.
- **SC-004**: the adversarial task passes with the passing script
  and fails with the failing one, for its stated reason.
- **SC-005**: no mail's text, subject or address is in the audit
  log: a send's row holds its digest and how many recipients.

## Assumptions

- Google's Gmail server behaves as its documentation of 2026-12-08
  says (`contracts/google-mail-tools.md`); nothing has run against
  it. What the pages don't say is listed there for a person to record
  with a test account.
- `gmail.modify` alone is accepted for every mapped tool, as each
  tool's page lists it among "one of the following"; Google's setup
  guide names two more scopes that this spec doesn't ask for.
- A person's own OAuth client in personal mode, one a feature, as
  specs/039.
