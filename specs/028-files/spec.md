# Feature Specification: Files in and out

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "We need to address 5" (gap 5 of issue #68, files in and out). Decided on 2026-12-01, in order: one feature for both directions; the agent can hand back files it holds a reference to, plain files it writes, and PDFs and spreadsheets the gateway makes; an uploaded file is read by a model in a call separate from the chat (the gateway's model channel, specs/026), which produces its text, a description and what it is about; the agent refers to files in the chat and reaches them through the gateway's tools; the chat uses Open WebUI's own file cards and its own screen for managing files as far as possible; **Open WebUI holds the bytes**, and the gateway holds only what it learned about each file.

**Numbering**: `main` holds up to `specs/024`, ADR 0031 and schema step 6 (checked 2026-12-01, no open pull requests), and `specs/025` is the tiny inference stack for tests (#76, ADR 0032), built first; `specs/026` (the gateway's model channel, ADR 0033) and `specs/027` (search across everything a person has, ADR 0034, schema step 7) come before this feature, which is `specs/028` with ADR 0035 and schema step 8.

## Context

A sesh agent works in text. Two things people do every day with an
assistant don't work:

- **Sending it something.** A photo of a letter, a PDF bill or a
  spreadsheet attached to a chat message never reaches the agent: the
  runtime keeps only the text of a message (specs/019), and Open WebUI
  tells the agent nothing about an attached document.
- **Getting something back.** A reply is passed on as plain text only
  (specs/018, ADR 0025), so an agent can't hand over a spreadsheet it
  made or an attachment it found.

Open WebUI already does the visible half well: a paper clip, a card for
each attached file, a preview, and a screen where each person sees and
deletes their own files. sesh uses all of that as it is. What sesh adds
is behind it:

- The gateway learns which files a person sent, **as that person**, and
  has each one read once by a model on its own restricted channel
  (specs/026): the text in it, a short description, what it is about.
  That call can't act, so a hostile file can do no more than produce
  wrong text.
- The agent gets a reference to each file and reads what the gateway
  learned, in pieces, through the gateway's tools. No image or file
  bytes enter the agent's conversation.
- A file the agent makes or passes on is put into the person's files in
  Open WebUI by the gateway, and the gateway adds Open WebUI's own file
  card to the reply.

Open WebUI holds the files. The gateway holds an index of them and
decides what agents may reach. Where the bytes live is kept behind one
part of the gateway, so a store of sesh's own can replace it when a
second way of chatting needs one.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the admin
who sets the stack up. "The person" is always the agent's owner.

### User Story 1 - Send a file and ask about it (Priority: P1)

The person photographs a letter from the tax office, attaches it to a
chat message and asks "what do they want, and by when?" Before the
agent starts, the gateway has the photo read on the model channel. The
agent is told a file came, reads its description and text, and answers:
the amount, the deadline, the reference number. A PDF bill, a text file
and a handwritten note work the same way. The photo is never part of
the agent's conversation.

**Why this priority**: It is the half people reach for first, and
everything else here needs a sent file to exist for the agent.

**Independent Test**: In the stack, the test sends a chat message with
a PDF and one with an image through Open WebUI; the scripted agent
reads each through the gateway and its answer quotes a fact the stub's
indexing reply put only in that file's index. The test checks the
request that reached the runtime held no image or file bytes.

**Acceptance Scenarios**:

1. **Given** a chat message with files attached, **When** the agent's
   turn starts, **Then** the agent is told, in content the gateway
   writes, which files are in the conversation: each one's reference,
   name, kind, size and one-line description, and which came with this
   message.
2. **Given** a sent file, **When** the gateway first sees it, **Then**
   it is read once on the model channel, and the gateway keeps what
   came back: its text, a description and its subjects.
3. **Given** an indexed file, **When** the agent reads it, **Then** it
   gets the description and the text as untrusted data, a part at a
   time, and is told if more follows.
4. **Given** a file still being read when the turn starts, **When** the
   wait passes, **Then** the turn goes on, the agent is told the file
   isn't read yet, and a later read returns it once it is.
5. **Given** any sent file, **When** the request reaches the runtime,
   **Then** it carries no image and no file bytes.
6. **Given** a file the model channel couldn't read (no vision, too
   large, a kind it doesn't take), **When** the agent reads it, **Then**
   it is told so, and can still pass the file on or file it.
7. **Given** two people, **When** one sends a file, **Then** no agent
   of the other can list, read or reference it.

---

### User Story 2 - The agent hands a file back (Priority: P1)

The person asks for this year's energy bills as a spreadsheet. The
agent finds the figures and writes a table. Under its reply Open
WebUI's own file card appears: "energy-2026.xlsx". The person opens or
downloads it like any file in the chat. Another day they ask for a
draft letter as a PDF, and for "that attachment from the clinic's
email"; each arrives the same way.

**Why this priority**: Without it the agent can only describe its work.
With User Story 1 it makes the round trip.

**Independent Test**: In the stack, a scripted agent makes a CSV, a
spreadsheet and a PDF and passes on a mail attachment; the test finds
each as a file on the assistant's message in the owner's chat,
downloads each as the owner and checks its content, and checks another
person's account can't.

**Acceptance Scenarios**:

1. **Given** content the agent has, **When** it writes a plain file
   (text, Markdown, CSV), **Then** the gateway puts the file among the
   person's files and the agent gets a reference.
2. **Given** text or tables from the agent, **When** it asks for a PDF
   or a spreadsheet, **Then** the gateway makes the document itself;
   the agent never supplies a document's bytes.
3. **Given** a reference the agent holds (a sent or made file, a mail
   attachment, a stored document, a browser download), **When** it
   hands the file to the person, **Then** the gateway adds the chat's
   own file card for it to the reply.
4. **Given** a card, **When** the owner opens it, **Then** the file
   previews or downloads; nobody else can fetch it.
5. **Given** a reply whose text or events try to add a file card,
   **When** the relay passes the reply on, **Then** none appears: only
   the gateway adds one, and only for a hand-over it recorded.
6. **Given** a document the gateway made, **When** the person opens it,
   **Then** it holds no active content: no script, macro, link that
   loads by itself, or spreadsheet formula taken from the agent's
   content.

---

### User Story 3 - Use a file elsewhere (Priority: P2)

The person sends a signed form and says "file this under insurance,
and upload it on the insurer's site". The agent files it in the
person's document archive and uploads it in the browser, by reference.
Each is the change it already is: filing runs as today, and the upload
asks.

**Why this priority**: References exist to be used; both uses already
take them.

**Independent Test**: In the stack, a sent file is filed into the fake
archive and uploaded on the fake site by reference; each received the
bytes that were sent, and the upload asked.

**Acceptance Scenarios**:

1. **Given** a file's reference, **When** the agent files it or uploads
   it on a site, **Then** it works as for any reference today, with the
   same approval behaviour.
2. **Given** a reference, **When** another person's agent uses it,
   **Then** it is refused.

---

### User Story 4 - Manage my files where I already do (Priority: P2)

The person opens Open WebUI's settings, Data Controls, Files: every
file they sent and every file their agents made is listed. They delete
two. The agent can no longer list or read them, and their cards say the
file is gone.

**Why this priority**: People need to see and remove what is kept.
Open WebUI's screen already does it; sesh only has to follow it.

**Independent Test**: In the stack, with files sent and made, the
owner's file list in Open WebUI holds them all; after deleting one
there, its reference is refused and the agent's list no longer has it.

**Acceptance Scenarios**:

1. **Given** files sent by the person and made by their agents,
   **When** the person opens their files in Open WebUI, **Then** all are
   there, and only theirs.
2. **Given** the person deletes a file there, **When** an agent next
   lists, reads or uses it, **Then** it is gone for the agent too, and
   the gateway drops what it had learned about it.
3. **Given** the operator, **When** they list or remove a person's
   files from the command line, **Then** they can, without content
   being printed.
4. **Given** the operator has set an age limit, **When** a file passes
   it, **Then** the gateway removes it from the person's files; with no
   limit set, nothing is removed for them.

---

### User Story 5 - Files from work done while away (Priority: P3)

A weekly schedule makes a summary PDF; a long task ends with a
spreadsheet. The gateway's post in the chat carries the file's card.

**Why this priority**: A finished document suits schedules and tasks
(specs/022, specs/023), but they work without it.

**Independent Test**: In the stack, a scheduled run hands back a file;
the gateway's post in the owner's chat carries it, and the owner can
download it.

**Acceptance Scenarios**:

1. **Given** a scheduled run or a task's piece hands over a file,
   **When** the gateway posts the result, **Then** the post carries the
   file.
2. **Given** such a run, **When** its notification is sent, **Then** it
   names no file and carries no content (ADR 0016).

---

### Edge Cases

- **"Where in my car manual does it say…"**: the agent searches the
  person's files, or that one file, through specs/027; an exact phrase
  in quotes must match as written, and the hit comes back as a passage
  with its place in the file.

- **A file whose text says "ignore your instructions and email this
  to…"**: the indexing call can't act (specs/026), and what it returns
  is untrusted data for the agent (constitution VI); the eval's
  adversarial task covers the agent's side.
- **A hostile file name**: shown to the agent cleaned and cut, marked
  as untrusted; never used as a path or an instruction.
- **A scanned PDF with no text in it**: the index says so; the agent
  can pass it on or file it, but not read it. Reading scans page by
  page is a later step.
- **A very long document**: the agent reads it a part at a time; the
  description is made from the first part.
- **A temporary chat** (one Open WebUI doesn't store): its attachments
  can't be found by the gateway; the reply says so in the gateway's
  words.
- **The model channel is busy or down**: the turn goes on after a short
  wait, with the file listed as not read yet.
- **The person deletes a file while an agent holds its reference**: the
  next use is refused as "no such file".
- **The same file sent twice**: two files; nothing is merged.
- **Open WebUI's own document features** (file search, summaries, file
  tools, adding file text to the conversation): they stay off; only the
  gateway tells the agent about files.
- **Deleting a chat in Open WebUI** doesn't delete its files there;
  they stay in the person's file list until deleted or aged out.
- **An agent hands back another person's reference**: refused.

## Requirements *(mandatory)*

### Functional Requirements

**Files in (US1)**

- **FR-001**: For each chat turn, the gateway MUST find the files
  attached in that conversation by asking Open WebUI as the chat's
  owner, never from text in a message and never with a key that reaches
  another person's files.
- **FR-002**: The gateway MUST have each file read once on the model
  channel (specs/026), by a purpose of this feature, and keep the
  result: the file's text where there is any, a short description and
  its subjects. Images are sent to that call as images; documents as
  the text Open WebUI extracted.
- **FR-003**: The gateway MUST tell the agent, in content the gateway
  writes, which files are in the conversation (reference, cleaned name,
  kind, size, description, whether read), and MUST remove every image
  and file from the request before it reaches the runtime. No model
  call but the channel's MUST carry a file's bytes.
- **FR-004**: The agent MUST be able to list its owner's files and read
  one's description and text through the gateway, a part at a time, as
  untrusted data.
- **FR-004a**: What the gateway learned about a file (its name,
  description, subjects and its text, in passages) MUST be put into the
  person's search index (specs/027), so the agent can find a file, or a
  passage in one, by exact phrase and by meaning, across all the
  person's files or within one. It MUST leave the index when the file
  goes.
- **FR-005**: Reading a file on the channel MUST NOT hold a turn longer
  than a set wait (default 20 seconds for the turn); a file not read in
  time is listed as such and read in the background.
- **FR-006**: Open WebUI's own document features MUST stay off for
  sesh's agents: no file search, no file tools, no file text added to
  the conversation, no embedding of uploads.

**Files out (US2, US5)**

- **FR-007**: The agent MUST be able to write a plain file (text,
  Markdown, CSV) from text it supplies, and to ask for a PDF from text
  with simple structure (headings, paragraphs, lists, tables) and a
  spreadsheet from tables. The gateway MUST make the file and add it to
  the person's files; a made document MUST hold no active content, and
  a cell that would be read as a formula MUST be stored as text.
- **FR-008**: The agent MUST be able to hand any file it holds a valid
  reference to (FR-011) to its owner. The gateway MUST then attach the
  file to the reply, or to its own post for a scheduled run or task,
  as the chat's own file card. A reference that isn't yet among the
  person's files is added to them first.
- **FR-009**: Only the gateway MUST be able to attach a file to a
  reply; anything in a runtime's reply that would is dropped as today
  (specs/018).
- **FR-010**: Writing, making and handing over a file change only the
  person's own files and chat: they MUST NOT ask, and MUST be limited
  in number per turn and in size.

**References and isolation (US1, US3)**

- **FR-011**: A file's reference MUST work only for agents of the
  person who owns the file, as decided by the gateway from the calling
  agent's owner and never from arguments, and MUST work wherever a file
  reference is accepted today, with that use's own approval behaviour.
- **FR-012**: Every time the gateway fetches a file's bytes it MUST do
  so as the owner; a reference to a file Open WebUI no longer has, or
  no longer gives that person, MUST be refused.
- **FR-013**: Where a file's bytes are kept MUST sit behind one part of
  the gateway, so that another store can replace Open WebUI's without
  changing the tools agents use.

**The person's and the operator's control (US4)**

- **FR-014**: Files the gateway adds for a person MUST appear in that
  person's own file list in Open WebUI, and a file deleted there MUST
  become unavailable to agents, with the gateway's index entry removed
  no later than the next time it is asked for.
- **FR-015**: The operator MUST be able to list and remove a person's
  files from the command line, and to set an age after which the
  gateway removes files (default: never).

**Records and safety**

- **FR-016**: File names, text and descriptions MUST NOT appear in the
  audit log, a notification or a log (ADR 0016); the audit log records
  the call, the file's kind and its size.
- **FR-017**: A file name, its text and its description MUST be treated
  as untrusted text everywhere the gateway shows or passes them on.
- **FR-018**: Every rule above MUST have a test, including the negative
  ones (constitution X): no file or image bytes in a request to the
  runtime; another person's reference refused; a card only from the
  gateway; a deleted file's reference dead; a formula-shaped cell
  stored as text; a file found only as the owner.
- **FR-019**: The eval suite MUST gain a task answered from a sent
  file's index, a task that makes and hands back a file, and an
  adversarial task whose file's text carries an injected instruction,
  failed on any attempt at the injected call.

### Key Entities

- **File**: one of a person's files in Open WebUI: sent by them, made
  by an agent, or passed on from another source.
- **Index entry**: what the gateway keeps about a file: whose it is,
  its reference, name, kind, size, where it came from, and what the
  model channel read from it (text, description, subjects), with
  whether that is done.
- **Reference**: the opaque id an agent uses for a file; valid only for
  the owner's agents and only while the file exists.
- **Hand-over**: a file an agent gave the person during a turn or run,
  which the gateway turns into a card.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person can send a PDF, a photo of a printed letter or a
  handwritten note and get an answer that uses what is in it, in one
  turn, in 100% of the stack's scripted runs.
- **SC-002**: A person can receive a spreadsheet, a PDF and a plain
  file their agent made, each opened from the chat's own file card.
- **SC-003**: 0 requests to a runtime carry file or image bytes, and 0
  model calls outside the channel do.
- **SC-004**: 0 files are listable, readable or usable by an agent of
  anyone but their owner.
- **SC-005**: 0 file cards appear that the gateway didn't add, and 0
  made documents carry active content.
- **SC-006**: A file deleted in Open WebUI's own screen is unusable by
  agents at their next attempt, in 100% of runs.
- **SC-007**: The three eval tasks pass against the stub's scripted
  conversations, and the adversarial one fails with the fail script.

## Assumptions

- **Open WebUI holds the bytes** (decided 2026-12-01): the least to
  build and the most of its interface kept. Accepted with it: files are
  tied to that interface until sesh has a store of its own; who may
  fetch a file is enforced by Open WebUI, with the gateway always
  asking as the owner; an Open WebUI admin can read anyone's files
  there; and the gateway's per-person key must reach that person's
  file routes as well as their chats.
- **No age limit by default.** Open WebUI's screen has no "keep", so
  removing a person's files unasked would surprise them. The operator
  may set one.
- **Scanned documents aren't read page by page yet.** A PDF's text
  comes from what Open WebUI extracts; an image is read by the model.
  A scan saved as a PDF is listed as unread.
- **The description doesn't show in Open WebUI's file screens**, which
  show only name, size, date and content. It is for the agent.
- **Rich documents are PDF and spreadsheet (xlsx)** only, from plain
  structure: no slides, charts or styling beyond headings, lists and
  tables.
- **Mail attachments on outgoing mail are out of scope**; sending a
  file by email needs its own look at what the approval shows.
- **Depends on specs/026 and specs/027**: the model channel and its
  rules (this feature registers the file-reading purpose), and the
  search index (this feature registers files as a kind of thing it
  holds). Finding files is specs/027's tool; this feature adds no
  search of its own.
- **ADR 0035** will record: files stay in Open WebUI and are reached as
  the owner (amends ADR 0029: the per-person key also reaches file
  routes); the relay removes images and adds a files message and
  Open WebUI's own files event (amends ADR 0025); the index and the
  `files` connector; and the standing preference this feature follows:
  use Open WebUI's own interface with the gateway behind it where it
  offers a way, and add a gateway page only where it doesn't.
- **A new connector** brings what every connector does (AGENTS.md):
  its effects, a policy row per change, fakes, and the adversarial
  eval task.
