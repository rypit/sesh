# Feature Specification: One path for every file in sesh

**Feature Branch**: `claude/project-thread-tnq7uc`

**Created**: 2026-12-22

**Status**: Draft

**Input**: The owner, 2026-12-18, on unifying `docs` and `files`: "I'd
like to plan out a way to unify docs and files so that anything the user
uploads is serviced by the same features and we can converge the
feature into 1", then "I'd like sesh to own these files and to move away
from openwebui. Also of possible for uploaded files we should store
their meta data such as creation time and exif data such as location
info etc", and "Also for pdf uploads or large docs, I'd like to ocr them
if possible". After specs/103 (the test files and one test path) was
built, 2026-12-21: "So is this change only for tests", then "I honestly
wanted one path for all uploaded files within sesh." The owner,
2026-12-21: "please remember to always use speckit".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - sesh keeps every file itself (Priority: P1)

A person sends a photo in chat, the agent makes a PDF for them, and the
agent saves a file it downloaded in the browser. All three land in one
place: sesh's own store, owned by that person alone, with one entry each.
The chat app is only where a file comes in and where a handed-over file
is shown; sesh reads, searches, passes on and keeps the copy it holds.

**Why this priority**: everything else (one reader, metadata, folding in
documents) stands on sesh holding the bytes. Today a chat upload's bytes
live in Open WebUI and a filed document's in Paperless.

**Independent Test**: send a file, make one and pass one on; each has
one entry, its bytes come back from sesh's store, another person's id
answers as unknown, and nothing reads the chat app's copy after arrival.

**Acceptance Scenarios**:

1. **Given** a file the person attached in a chat, **When** the agent's
   turn begins or it lists the person's files, **Then** sesh copies the
   file's bytes into its own store once and every later read uses that
   copy.
2. **Given** a file the agent writes or makes, **When** it is made,
   **Then** it is kept in sesh's store only, and reaches the chat app
   only when the agent hands it to the person.
3. **Given** a reference from another tool (a browser download), **When**
   the agent hands it over or keeps it, **Then** it becomes one of the
   person's files in sesh's store.
4. **Given** a file the person deleted from the chat app, **When** sesh
   next looks at their files, **Then** sesh forgets it too, as today.
5. **Given** another person's file id, **When** an agent asks for it in
   any action, **Then** the answer is the same as for an id that never
   was, and nothing about it is read.

---

### User Story 2 - Every file is read one way, by sesh (Priority: P1)

Every file, whatever its kind and however it arrived, is read by one
pipeline sesh runs: text documents and office files have their text
taken out, every PDF page without text and every scan is OCR'd, and
pictures (including phone photos in HEIC, WebP and GIF) are read by the
model that reads images, with OCR beside it. A long scan is read in
batches, so a chat never waits on it, and what is read so far is
readable and searchable.

**Why this priority**: the owner asked for OCR of PDF uploads and large
documents; today scans and phone photos are never read, and office files
depend on Open WebUI's extractor.

**Independent Test**: run the corpus through the path; every row's state
and words match its new expectation, and no read asks the chat app for
text.

**Acceptance Scenarios**:

1. **Given** a scanned PDF, a TIFF scan or a rotated scan, **When** it is
   read, **Then** its words come back from OCR, the rotated one turned
   upright.
2. **Given** a PDF whose first page has text and second page is a scan,
   **When** it is read, **Then** both pages' words come back.
3. **Given** a HEIC, WebP or GIF photo, **When** it is read, **Then** the
   model that reads images reads it (GIF: its first frame).
4. **Given** a DOCX, ODT, XLSX, PPTX or RTF file, **When** it is read,
   **Then** its text comes from sesh's own reader, not the chat app.
5. **Given** a PDF longer than one batch of pages, **When** it is being
   read, **Then** files.read says how many pages are read so far and
   gives their text, and library.search finds them.
6. **Given** a file whose bytes aren't the kind its name or type says (a
   PNG named .pdf), a picture with absurd dimensions, or an archive,
   **When** it is read, **Then** it is marked unread with the gateway's
   reason and nothing in it is decoded further.
7. **Given** a PDF with JavaScript or a document with macros, **When** it
   is read, **Then** only its text is taken; nothing in it runs and the
   reader has no network.

---

### User Story 3 - When and where a file was made is kept (Priority: P2)

A photo keeps when it was taken (with its time zone when the photo has
one, marked as local time when it doesn't), the camera, its size, and
where it was taken. A document keeps when it says it was created and who
it says wrote it. The agent sees when, the camera and the size; the exact
place stays in sesh's store. A photo that leaves sesh through another
tool goes without its location.

**Why this priority**: the owner asked for creation time and EXIF data
such as location; location is the sensitive part, so it stays home.

**Independent Test**: the GPS photo's entry holds its time, zone and
coordinates; files.list and files.read show the time and camera but no
coordinates; the bytes another tool receives carry no GPS.

**Acceptance Scenarios**:

1. **Given** the GPS-tagged JPEG and HEIC, **When** they are read,
   **Then** their entries hold the time taken, its zone and the
   coordinates, and the agent's view holds the time and zone only.
2. **Given** a photo with a time and no zone, **When** it is read,
   **Then** its time is kept and shown as local time with no zone.
3. **Given** a PDF or office file, **When** it is read, **Then** its
   created time and author are kept as the file's own claim.
4. **Given** a photo with a location, **When** another tool takes it by
   reference (a browser upload, a mail attachment), **Then** the bytes
   it gets carry no location; files.give to the person hands over the
   original.
5. **Given** any metadata value, **When** anything is written to the
   audit log, a log or a notification, **Then** no metadata value is in
   it.

---

### User Story 4 - Keeping a document is a mark on the same file (Priority: P2)

An agent keeps a file it or the person wants kept, with a title and
tags, in place of filing it in a separate documents app. A kept file is
found by the same search as any other file and is never removed by the
age limit. The separate documents feature and Paperless go away.

**Why this priority**: one feature, one store and one search for every
file is the ask; a second app for "documents" is the split it removes.

**Independent Test**: keep a file by id and one by reference; both are
listed as kept with their titles and tags, found by library.search, and
survive the age limit; the documents feature, Paperless and everything
they declared are gone from the stack.

**Acceptance Scenarios**:

1. **Given** one of the person's files, **When** the agent keeps it with
   a title and tags, **Then** files.list shows it kept, with its title
   and tags, and library.search finds it by its title.
2. **Given** a reference from the browser, **When** the agent keeps it,
   **Then** it is added to the person's files and kept.
3. **Given** a kept file older than the age limit, **When** housekeeping
   runs, **Then** it stays.
4. **Given** the stack, **When** it starts, **Then** it runs no
   Paperless, no documents feature, and none of their networks,
   databases or credentials.

---

### Edge Cases

- A chat upload larger than sesh keeps (25 MB): it gets an entry marked
  unread with the reason, and no bytes are copied.
- The chat app is down when a new chat file is seen: the file is entered
  the next time it can be reached; nothing half-copied is kept.
- The reader is down or slow: the file waits and is read later; a
  reading that runs past its time marks that batch unread with the
  reason, and the rest is not tried again forever.
- A PDF longer than the page cap: pages past it are marked unread, with
  the reason, and the rest is read.
- An empty file: unread, "no text could be taken from it".
- The same photo sent twice: two entries, as two sends; their hashes
  match (de-duplication is not in this spec).
- An agent asks to keep or hand over a file it has no id or reference
  for: refused as unknown.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: sesh MUST keep the bytes of every one of a person's files
  in its own store, under the person's ownership, and read, search,
  pass on and hand over from that copy.
- **FR-002**: A file the person attaches in a chat MUST be copied into
  sesh's store the first time sesh sees it (before a turn, or when the
  agent lists files), and the chat app's copy MUST NOT be read again
  except to know whether the person deleted it.
- **FR-003**: A file the agent writes or makes MUST be kept in sesh's
  store only; it reaches the chat app only when handed to the person.
- **FR-004**: Every file MUST be read by one pipeline that sesh runs in
  a sandbox with no network: text taken from text documents, office
  files (DOCX, DOCM, ODT, XLSX, PPTX, ODS, ODP, RTF) and PDF pages with
  text; OCR for PDF pages without text and for scans; pictures (PNG,
  JPEG, HEIC, WebP, GIF, TIFF) turned into a form the model reads and
  read by it, with OCR beside it.
- **FR-005**: A PDF MUST be read in batches of pages as background work,
  up to a page cap set by the operator; what is read so far MUST be
  readable and searchable, and the remaining pages are counted.
- **FR-006**: A file whose bytes don't match its kind, a picture over the
  pixel limit, an archive, or a file over the size limit MUST be marked
  unread with the gateway's own reason, without decoding it further.
- **FR-007**: sesh MUST keep a fixed, typed set of facts from inside each
  file: for a photo, when taken, its zone or that it has none, camera,
  width and height, latitude and longitude; for a PDF or office file,
  when created, its author, its page count. It MUST keep no other
  metadata.
- **FR-008**: The agent MUST see a file's time taken or created, camera,
  size and pages, and MUST NOT see its coordinates.
- **FR-009**: Bytes passed to another feature by reference MUST carry no
  location; a file handed to the person MUST be the original.
- **FR-010**: An agent MUST be able to keep a file (by id or by
  reference) with a title and tags; a kept file MUST be listed as kept,
  found by library.search by its title, and exempt from the age limit.
- **FR-011**: The documents feature, Paperless and everything that exists
  only for them (its service, Redis, database, role, volumes, networks,
  credential, backup entries, eval task, fake and doctor checks) MUST be
  removed.
- **FR-012**: No file's name, text, reading or metadata value MUST reach
  the audit log, a log or a notification.
- **FR-013**: Every action MUST refuse another owner's file exactly as an
  unknown one, and the conformance walk MUST pass untouched.
- **FR-014**: The corpus from specs/103 MUST be run through this path at
  the feature-test level (the reader faked per fixture) and at the stack
  level (the real reader), each row's expectation updated to what this
  path does.

### Key Entities

- **File**: one of a person's files: id, name, kind, size, where it came
  from (sent, made, passed), its state (waiting, reading, read, unread
  with a reason), its reading (description, subjects, text), pages read
  of pages, whether kept (title, tags), its facts (when, zone, camera,
  size, place, author), and the chat app's copy, if it has one.
- **File bytes**: the bytes of one file, under the same owner, apart
  from its entry.
- **Reader**: the sandboxed pipeline that turns bytes into text, a
  picture the model reads, and the facts; it holds nothing and reaches
  nothing.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Every corpus row that specs/103 marked for a later step
  ("converter", "store", "metadata", "keep") reads as that row's later
  says, at the stack level, except place names (Assumptions).
- **SC-002**: No request to the chat app for a file's text is made by
  any action or background work.
- **SC-003**: The stack runs one service fewer for documents (Paperless,
  its Redis) and gains one (the reader); the agent's tool list shrinks
  by the documents feature's four tools and gains one (keep).
- **SC-004**: A 300-page scan read in batches never makes a chat turn
  wait for it, and its pages become searchable as each batch lands.

## Assumptions

- Bytes live on the gateway's own volume, one folder for each owner,
  with each file's entry in Postgres under row-level security, up to the
  25 MB file limit that holds today (the owner's answer, 2026-12-22).
- Paperless is removed with no migration (0 active users; ADR 0043 d30).
- Place names for coordinates (an offline city list), a searchable PDF
  copy, conversions and edits, and a person's files card are later
  specs; the plan names their order.
- OCR is English to start; the vision model is not used as a fallback
  for pages OCR reads badly.
- Retention stays as today: no age limit unless the operator sets one,
  and kept files are exempt.
- The chat app stays the way files come in and the place a handed-over
  file is shown until the owner decides about Open WebUI.

## Clarifications

### Session 2026-12-22

No question changes what is built enough to stop for; the plan's
decisions left open were taken at its leans and are recorded here for
the owner to overturn on the pull request:

- Q: Paperless: drop it or keep it as an optional archive? → A: Drop it
  (decision 1).
- Q: Where do the bytes live? → A: ~~Postgres, under row-level security
  (decision 2)~~; the owner chose a volume (session below).
- Q: The reader: sesh-built, or Gotenberg plus a reader? → A: sesh-built,
  one component (decision 4), in Rust, using Tesseract, Poppler, ExifTool
  and libheif inside it.
- Q: What does the agent see of a location? → A: Nothing yet; the place
  stays in the store until place names are built (decisions 9 and 10).
- Q: A photo leaving home? → A: Its location is taken off (decision 11).
- Q: Retention? → A: As today, kept files exempt (decision 6).
- Q: The name? → A: `files` (decision 8).
- Q: A file the person deletes in the chat app? → A: sesh forgets it
  too, as today, for a file that came from the chat.

### Clarify scan, 2026-12-22

The taxonomy scan found these partial; each answered at a reasonable
default, none needing the owner before the build:

- Q: How large a batch, how many pages, how long? → A: 10 pages a batch,
  500 pages a file, 120 seconds a batch; each an operator setting.
- Q: How large a picture is decoded? → A: At most 50 million pixels;
  larger is unread with the reason, before its pixels are decoded.
- Q: What does a file being read look like to the agent? → A: Its state
  is "reading", with the pages read of the pages it has, and its text so
  far.
- Q: Does the backup grow? → A: Yes: the bytes are on the gateway's
  volume, which `sesh backup` archives as it does every data volume,
  with the gateway paused while it is copied.
- Q: Is a file's hash kept? → A: Yes, its SHA-256, so the same photo sent
  twice can be told later; nothing de-duplicates in this spec.

### Session 2026-12-22, the owner on the pull request

- Q: Are binaries stored in Postgres? Keep them there or move them to a
  volume? → A: Move to a volume (RJ, 12:14 AM ET). Each file's bytes
  live on the gateway's own volume, in a folder for its owner; its
  entry, state, facts and text stay in Postgres under row-level
  security. The database and its dumps stay small; the volume is backed
  up and restored like every other data volume.
