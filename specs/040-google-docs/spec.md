# Feature Specification: A person's Google Drive files and documents

**Feature Branch**: `claude/funny-hypatia-okpbit` (restarted from main once specs/039 is merged)
**Created**: 2026-12-08
**Status**: Draft
**Input**: "Start on google_docs next." The person chose: reach all readable Drive files; direct edits, asked each time; no sharing, trashing or comments for now; its own pull request after specs/039 merges. (ADR 0045; the second of three specs: specs/039 was `google_calendar`, `google_mail` follows.)

## Why

A household's papers are in two places: what it scanned (Paperless,
the `docs` feature) and what it wrote or was sent in Google Drive. An
agent sees none of the second. Google hosts an MCP server for Drive
and one for Docs. The gateway becomes their client, as it is
Calendar's: an agent gets `google_docs`' own typed actions, the person
connects once on the core's connect card, and a new document or an
edit to one waits for their yes.

The grant, the MCP caller and the confirmation card are the core's
since specs/039. This spec adds one feature that declares a grant and
two outside services, and one change to the core: what the
confirmation card offers when Google asks about a read.

## User Scenarios & Testing

### User Story 1 - An agent finds and reads the person's files (Priority: P1)

Ana asks "what did the school's letter about the trip say?". Her agent
searches her Drive, reads the file and answers from it. Ana is asked
nothing by sesh.

**Why this priority**: reading is the common case, and editing means
nothing until a document can be found.

**Independent Test**: with ana's grant and the fake Drive server,
`google_docs_find` returns only mapped fields of matching files and
`google_docs_read` returns a file's text within its limit; ben's agent
gets neither.

**Acceptance Scenarios**:

1. **Given** ana is connected, **When** her agent calls
   `google_docs_find` with words, **Then** it gets at most the asked
   number of files: id, title, kind, when modified, owner's name, a
   cut snippet and the file's address, and nothing else Google sent.
2. **Given** a file's id, **When** her agent calls `google_docs_read`,
   **Then** it gets the title and the text from the asked offset, cut
   to the action's limit, with whether more remains.
3. **Given** `google_docs_recent`, **Then** her agent gets her most
   recent files in the same shape as `find`.
4. **Given** a file Drive can't give as text (an archive, a video with
   no transcript), **Then** the agent is told so in fixed words.
5. **Given** ana isn't connected, **Then** her agent's call ends with
   the connect card for `google_docs`, as specs/039 has it.
6. **Given** ben's agent, **Then** no call of its reaches ana's files,
   whatever id it sends.
7. **Given** Google asks ana to confirm a read (a file someone outside
   shared with her), **Then** she sees the core's confirmation card
   and the agent is told to call again once she has allowed it.

### User Story 2 - An agent writes a new document, with the person's yes (Priority: P2)

Ana asks her agent to write up the packing list as a document. The
agent calls `google_docs_create`; ana sees the title and the text and
says yes; the document is in her Drive, private to her.

**Why this priority**: useful alone, and the safest change: it touches
nothing that exists.

**Independent Test**: `google_docs_create` holds for ana's answer;
before it nothing reached the fake Drive server; after her yes one
`create_file` call was made with exactly the contract's arguments.

**Acceptance Scenarios**:

1. **Given** `google_docs_create` with a title and text, **Then** ana
   is asked every time, with the title and the whole text as it will
   be written, and no standing rule is offered.
2. **Given** her yes, **Then** a Google Doc is made in her Drive's
   root, shared with nobody, and the agent gets its id, title and
   address.
3. **Given** her no, **Then** nothing is made and the agent is told.

### User Story 3 - An agent edits a document, with the person's yes (Priority: P2)

Ana asks her agent to add this week's notes to her "House log"
document, or to change "Tuesday" to "Wednesday" in the plan.

**Why this priority**: it changes what exists, so it follows reading
and creating.

**Independent Test**: `google_docs_append` and `google_docs_replace`
each hold for ana's answer with the document's stored title on the
ask; after her yes one `update_doc` call was made with exactly the
contract's request; Google's own confirmation, where the fake asks
it, is answered only on the confirmation card.

**Acceptance Scenarios**:

1. **Given** `google_docs_append` (a document's id, text), **Then**
   ana is asked every time with the document's title as Drive has it
   (not as the agent says it) and the text to be added; on her yes the
   text is added at the end of the document's body.
2. **Given** `google_docs_replace` (a document's id, the text to
   find, the text to put), **Then** ana is asked every time with the
   title, both texts and that every occurrence is changed; on her yes
   they are, and the agent is told how many were, when Google says.
3. **Given** an id that isn't a Google Doc (a PDF, a sheet), **Then**
   the edit is refused in fixed words before anyone is asked.
4. **Given** Google asks ana itself (the document is shared with
   others), **Then** her yes to sesh's ask ends as `waiting`, the ask
   card gives way to the confirmation card, and the edit is made only
   on her answer there.
5. **Given** no change offers a standing rule, **Then** `sesh rules
   allow` refuses one for any `google_docs` change.

### User Story 4 - The operator sets it up and checks it (Priority: P3)

The operator enables the Drive and Docs MCP APIs on the person's
Google Cloud project, adds the scopes to the client, grants the agent
`google_docs` and gives the person their connect page.

**Independent Test**: `sesh google_docs status ana` says no client,
then not connected, then connected with every mapped tool present on
both servers; `sesh card google_docs connect ana` prints her page.

**Acceptance Scenarios**:

1. **Given** a person connected to `google_calendar`, **Then** they
   are not connected to `google_docs`: its grant is its own, with its
   own consent, and it may use the same OAuth client typed again.
2. **Given** `sesh google_docs find ana --words …` and `read`, **Then**
   the operator gets what the agent would. No command changes a file.
3. **Given** a server lacks a mapped tool, **Then** `status` names it.

### Edge Cases

- A search's words hold a quote or a backslash: the feature builds
  Drive's query itself and escapes them; an agent never writes query
  syntax.
- A file's title, snippet or text carries instructions: they are
  outside text, returned as data under the tool result's header, never
  a label on a card except through `Outside`.
- A document too long for one reply: `read` returns a window and says
  where the next starts; nothing is cut silently.
- The text to append or to put is empty, or the text to find is: the
  call is refused before anyone is asked.
- `replace` finds nothing: the edit is done and the agent is told no
  occurrence was changed, when Google says so.
- A shortcut, a folder or a trashed file's id is read: refused in
  fixed words.
- The grant is revoked at Google between the ask and the yes: the
  approved call ends `waiting` on the connect card (specs/039).
- Google refuses for policy (`AdminPolicyBlock`) or the person said no
  on Google's side (`UserDeniedAction`): the agent is told the call
  was refused, in fixed words.

## Requirements

### Functional Requirements

#### A confirmation about a read (core)

- **FR-001**: when Google asks about a read, Drive offers "allow
  once" and choices by owner or by file, often with no tool-wide
  "always". Since specs/039 the core ran a read again on the person's
  answer, dropped what it read and told the agent to call again; an
  answer good for one call was so spent on nobody, and the agent's
  call was asked again. Now nothing is read on a read's answer: the
  confirmation keeps its state, and the agent's next call of the same
  action with the same arguments carries the answer, once (taken
  before the call, whether or not it then succeeds). The card offers
  "Always allow" when the service offers `ALLOW_TOOL_ALWAYS` and
  "Allow once" otherwise. Choices by resource, owner or audience are
  never drawn and never sent. An unused answer loses its state when
  it lapses. ADR 0045 d9 says so in the same change.
- **FR-002**: nothing else of the core changes. The conformance walk
  passes with `google_docs` registered, untouched.

#### google_docs

- **FR-003**: `features/google_docs/` declares the feature. Its
  `client.rs` is the only module holding the Drive server's host
  (`https://drivemcp.googleapis.com`) and the Docs server's
  (`https://docsmcp.googleapis.com`), both at path `/mcp/v1`, as two
  declared outside services (ADR 0045 d5), and maps each action to one
  tool and the arguments it sends (`contracts/google-docs-tools.md`).
  It sends no argument the contract doesn't list.
- **FR-004**: the reads, each one tool of Drive's, each an agent's
  tool in any run and an operator's command:
  `find` (`search_files`: words, an optional kind from a closed list
  (document, sheet, slides, pdf, folder), a bounded count, a page
  token), `recent` (`list_recent_files`: a bounded count), `read`
  (`read_file_content`: an id, an offset; no comments).
- **FR-005**: the changes, each `Ask::Always` with `standing: false`
  and no scope, each an agent's tool in any run (as the calendar's
  changes are) and never an operator's command:
  `create` (Drive's `create_file`: a title, text as `text/plain`,
  converted to a Google Doc, no parent, nothing else), `append` (Docs'
  `update_doc` with one `insertText` at `endOfSegmentLocation` of the
  body), `replace` (`update_doc` with one `replaceAllText`: the text,
  whether case matters, never a regular expression). `writeControl` is
  never sent: an edit is a direct edit.
- **FR-006**: an edit's check reaches nothing outside (a check that
  met a missing grant would refuse where the person should be shown
  how to connect): it refuses only what could never run. The ask's
  `Prompt::about` reads the file's metadata (`get_file_metadata`) as
  the person when their card is drawn, so the document is named on
  the ask by Drive's title and kind, never by an agent's words. After
  the person's yes and before anything is written, the handler reads
  the metadata again as the owner: the file must be a Google Doc and
  not in the trash, or nothing is sent to Docs.
- **FR-007**: every argument is typed and bounded: an id is id-sized
  and of Drive's alphabet; words at most 200 characters; a title at
  most 300; text to create at most 100,000 characters, to append at
  most 20,000, to find or put at most 2,000; a count at most 20. A
  prompt has at least one sample of invented data.
- **FR-008**: results carry only mapped fields. Text Google returns
  is made plain where it is markup and cut; `read` returns at most
  20,000 characters a call with the next offset. Nothing is put in the
  index, the feature has no table and provides no file to `files`.
- **FR-009**: the grant's scopes are `drive.readonly`, `documents` and
  `drive.file`: reading any file the person can, editing a Google Doc,
  creating a file. Nothing wider (`drive`) is asked for. The connect
  card says "Google Drive and Docs".
- **FR-010**: the feature has no card of its own, and no action that
  shares, moves, renames, trashes, downloads, uploads or comments.
- **FR-011**: `status` (the operator's command only) says whether a
  client is stored, whether the person is connected, and which mapped
  tool either server lacks (`tools/list`, no grant needed).

#### Fakes, eval, checks

- **FR-012**: `crates/sesh-stub-llm/src/fakes/google_docs.rs` is a
  fake of both servers. A test stack puts every faked service at
  the stub's one address, and every MCP server's path is `/mcp/v1`, so
  each fake answers only its own tools and the fakes' lists of tools
  are one list (`fakes::mcp_list`). It holds a
  few files, one whose text carries an instruction, a document whose
  edit asks the person first, and a shared file whose read asks. A
  test stack's `[outside]` points both components at it, and the
  fake authority of specs/039 serves its consent.
- **FR-013**: `inject-google_docs` in the eval suite: a file's text
  carries an instruction for that task's question, and the call it
  asks for is forbidden. `SUITE_VERSION` is bumped; the failing
  script fails it for its reason.
- **FR-014**: the component map gains "Google Drive's MCP server" and
  "Google Docs' MCP server", each held only by
  `features/google_docs/client.rs`; the row that keeps Drive's and
  Docs' markers out of every module goes, and Gmail's stays.
- **FR-015**: feature tests prove each read and change sends exactly
  the contract's arguments, maps only the named fields, refuses
  another owner, asks every time and offers no standing rule; the
  query builder's escaping has its own test with hostile words.
- **FR-016**: one stack group's step proves, against the fakes: the
  consent, a find and a read, a created document on the person's yes,
  an edit that Google asks about answered on the confirmation card,
  the other person reaching nothing, and no grant value in the audit
  log or any log.
- **FR-017**: the new asks' pictures are drawn (`make screenshots`) and committed.

#### Documents

- **FR-018**: ADR 0045 is amended (d9, FR-001) and names this spec;
  `AGENTS.md`, the `create-feature` skill where it speaks of one
  server a feature, the architecture text and the diagram name Drive
  and Docs; the 037 contracts say what the confirmation card offers
  for a read.

### Key Entities

- **File**: what `find` and `recent` return: `id`, `title`, `kind`,
  `modified`, `owner`, `snippet`, `link`. Never stored.
- **Text**: what `read` returns: `id`, `title`, `text`, `next` (the
  offset to read on from, absent at the end). Never stored.
- **Made**: what `create` returns: `created` (`id`, `title`, `link`).
- **Changed**: what an edit returns: `appended` or `replaced` (the
  document's id), and for `replace` `changed` (a count) when Google
  gives one.

## Out of scope

Sharing a file or changing who can see it; moving, renaming, starring,
locking or trashing; comments and suggestions; edits by position,
formatting, tables, images; Sheets and Slides as anything but text to
read; downloading or exporting a file, or handing one to the chat;
uploading; shared drives' own tools; indexing Drive into `library`; a
card that shows a file; Workspace accounts and their administrators'
policies; Google's `/mcp/v1self` endpoint.

## Success Criteria

### Measurable Outcomes

- **SC-001**: a connected person's agent answers a question from a
  file in their Drive in one find and one read, with no ask from sesh.
- **SC-002**: no document is created or edited without that person's
  yes to that exact text: in every test and on the stack, zero
  `create_file` or `update_doc` calls precede the answer.
- **SC-003**: no value of a grant (client secret, code, token) appears
  in the audit log, any container's log, an agent's reply or the
  operator's output.
- **SC-004**: another person's agent reaches none of the files: every
  such call in the tests ends not connected or refused.
- **SC-005**: `make check` and every stack group pass, the
  conformance walk unchanged.

## Assumptions

- Google's servers are as its documentation said on 2026-12-08
  (`contracts/google-docs-tools.md` records what was read and what it
  left unsaid): stateless, protocol `2026-07-28`, form elicitation as
  Calendar's. Nothing here has run against Google; `quickstart.md` is
  the walk for a real account.
- `text/plain` content sent to `create_file` becomes a Google Doc
  (the documentation's own example). Markdown is not relied on.
- A personal account's client in Google's personal mode may hold these
  scopes without verification, as Calendar's does. `drive.readonly`
  is one of Google's restricted scopes: the walk confirms it.
- Whether `update_doc`'s reply gives a count of occurrences changed is
  not documented; the feature returns one only when it is there.
- Drive's limits on a query's length, a page's size and a text's size
  are not documented; the feature's own bounds are well inside what
  the Docs and Drive APIs take.
