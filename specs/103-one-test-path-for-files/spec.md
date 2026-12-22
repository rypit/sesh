# Feature Specification: One test path for every kind of file

**Feature Branch**: `claude/project-thread-tnq7uc`

**Created**: 2026-12-21

**Status**: Draft

**Input**: The owner, 2026-12-18, on unifying `docs` and `files`:
"Images, documents, etc all tested the same", then "I'd like sesh to own
these files and to move away from openwebui. Also of possible for
uploaded files we should store their meta data such as creation time
and exif data such as location info etc", and "Also for pdf uploads or
large docs, I'd like to ocr them if possible". Shown the plan ("sesh:
one feature for documents and files", step 1: the test files and one
test path, run against today's `files` and `docs`) and asked whether to
write that first spec, 2026-12-21: "Yes"; then "Build it". The owner,
2026-12-21: "please remember to always use speckit", "Make sure to use
spec kit", and asked to rerun spec kit's steps over this spec: "Rerun
them".

## User Scenarios & Testing *(mandatory)*

### User Story 1 - One table says what happens to each kind of file (Priority: P1)

A developer changing how sesh handles files opens one table and reads,
for every kind of file a person may send, what sesh does with it today:
whether it is read and why not, what text comes back, whether a search
finds it, whether the documents feature takes it, and what the plan
wants instead. Today nothing shows this: `files` and `docs` are tested
apart, each with a few files made up for one test.

**Why this priority**: every later step of the plan (sesh's own store,
OCR, metadata, removing Paperless) changes what happens to some kinds of
file; without the table nobody can see what a step changed.

**Independent Test**: the corpus check passes on the committed files
and fails, naming the file, when one is added, removed or changed
without its row.

**Acceptance Scenarios**:

1. **Given** the committed corpus, **When** the corpus check runs,
   **Then** every file has one row, every row's file exists with the
   hash the row gives, and it passes.
2. **Given** a file added to the corpus with no row, **When** the check
   runs, **Then** it fails naming that file.
3. **Given** a fixture changed after its hash was written, **When** the
   check runs, **Then** it fails naming the row and the new hash.
4. **Given** a fixture over 256 KB, or a corpus over 2 MB, **When** the
   check runs, **Then** it fails saying which limit.

---

### User Story 2 - Every file takes the same steps in one test (Priority: P1)

One test takes every file in the table, picture or document, through
the same steps a file takes in sesh today, and checks each row. A new
kind of file is one new row and no new test code. When anything about a
row is not as written, the test says so for every row at once, so a
later change shows everything it changed.

**Why this priority**: "Images, documents, etc all tested the same" is
the owner's ask; this is the test that does it.

**Independent Test**: the test passes on main as it stands; change one
row's expectation and it fails with that one difference.

**Acceptance Scenarios**:

1. **Given** the corpus, **When** the test runs, **Then** each sent file
   arrives as the person's upload, is listed, is read or not as its row
   says, returns its row's words, is found by search, is refused to
   another person, is filed or refused by the documents feature as its
   row says, is handed over, and appears nowhere in the audit log.
2. **Given** a row for a file the agent makes, **When** the test runs,
   **Then** the agent makes it and it takes the same steps from being
   listed on.
3. **Given** a photo whose row records when and where it was taken,
   **When** the test runs, **Then** neither its entry nor its reading
   holds that time or place (no step keeps them today).
4. **Given** one row's expectation changed, **When** the test runs,
   **Then** it fails with a table holding exactly that difference.
5. **Given** a step that fails for one row, **When** the test runs,
   **Then** the rows after it are still checked.

---

### User Story 3 - The same rows on the real services (Priority: P2)

The same files go through the real Open WebUI and the real Paperless on
a full stack, so what their text extraction and OCR really give is in
the table, not what a fake was told to say.

**Why this priority**: the feature test stands in for Open WebUI's
extraction; only the real services show what a person's upload really
yields, which the store and OCR steps will be measured against.

**Independent Test**: `household_stack` passes in CI with every row's
`real` filled in; a row without one is printed as the line to write.

**Acceptance Scenarios**:

1. **Given** the corpus, **When** the stack step runs, **Then** every
   file is uploaded to Open WebUI as a person, read by the gateway, and
   checked against its row's `real`.
2. **Given** a file Open WebUI refuses at upload, **When** the step runs,
   **Then** it is recorded as refused and the step goes on.
3. **Given** the scans and the typed PDF, **When** the step files them
   in Paperless, **Then** whether Paperless's OCR lets the documents
   search find each one is recorded and checked.
4. **Given** a row without `real`, or `SESH_CORPUS_RECORD=1`, **When**
   the step runs, **Then** it prints the row's `real` line to write and
   doesn't fail on it.

---

### Edge Cases

- Open WebUI keeps a name it was sent, or only its last part: the stack
  step matches a file by either.
- Open WebUI refuses an empty file at upload.
- Paperless can refuse a file it can't read (a TIFF with no resolution);
  that is recorded, not a failed step.
- A file sesh can't read is found by search only by its whole name in
  quotes: the table records that as today's behaviour.
- The real extractor and OCR change with their versions: `real` is
  written again in the pull request that moves a pin.
- Paperless's OCR is slow: the stack step waits up to five minutes for
  the files it filed and records which it found.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: The corpus manifest MUST hold one row per fixture: its id,
  file, the kind it is sent as, its group (picture, text, scan, made,
  hostile), how it was made and its SHA-256, and what happens to it
  today in a chat (read, or unread with the gateway's reason), the
  words its text holds, the words search finds it by, whether the
  documents feature files or refuses it, the photo metadata it holds,
  what the plan wants later, and what the real services gave.
- **FR-002**: The corpus check MUST fail when a file has no row, a row
  has no file, a hash differs, a fixture is over 256 KB, the corpus is
  over 2 MB, a row's state is neither read nor unread, or a row says
  neither how it was made nor what comes later.
- **FR-003**: Every fixture MUST be made by the corpus script from
  made-up content: invented names, places, people and numbers, and
  locations only of public places. No fixture holds anyone's data.
- **FR-004**: The corpus MUST cover pictures (PNG, JPEG with and without
  GPS and time zone, HEIC, WebP, GIF, a photo of a printed page), text
  documents (PDF with text, DOCX, ODT, XLSX, PPTX, RTF, Markdown, CSV,
  plain text), scans (a scanned PDF, a PDF of one typed and one scanned
  page, a rotated scan, a TIFF), files the agent makes (plain, PDF,
  spreadsheet), and hostile files (a picture whose text is an
  instruction, a PDF with JavaScript, a DOCX with a macro, a PNG that
  claims huge dimensions, PNG bytes sent as a PDF, a name like a path
  with a control character, an empty file, a ZIP).
- **FR-005**: One feature-tier test MUST take every row through the
  same steps and check each: arrives as the person's upload with its
  kind and stand-in text; listed with its name cleaned and its size;
  read or not, with its reason; its text holds its words, and a photo's
  time and place are in neither its entry nor its reading; found by
  search within the file; refused to another person's agent on read
  and on reference; filed or refused by the documents feature; handed
  over; nothing of its name or words in the audit log.
- **FR-006**: The test MUST check every row before it fails, and fail
  with one table of differences (row, step, expected, found).
- **FR-007**: A made row MUST name the action and arguments that make
  it; the test makes it, then takes it through the same steps from
  being listed on.
- **FR-008**: A stack step MUST send every fixture through the real
  Open WebUI and the scans and the typed PDF through the real Paperless,
  and check each row's `real`: refused at upload, or read or not, the
  words read, and whether the documents search finds it after OCR. A
  row without `real` is printed with the line to write; with
  `SESH_CORPUS_RECORD=1` every row is printed and none checked.
- **FR-009**: No behaviour of `files`, `docs`, `library` or the core
  changes: only tests, fixtures, the manifest, the corpus script and
  the fake model router's answers.

### Key Entities

- **Fixture**: one made-up file in the corpus, under the name it is
  committed by.
- **Row**: a fixture's line in the manifest: what it is, how it was
  made, what happens to it today, what the real services gave, and what
  the plan wants later. A made row has an action in place of a file.
- **Difference**: a row, a step, what the row expects and what was
  found; a test collects them and fails once with all of them.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: The one test passes on main with today's gaps written as
  rows: HEIC, WebP, GIF and TIFF stored but not read in a chat; a
  scanned PDF not read in a chat; a document filed in `docs` not found
  by `library.search`; no photo metadata kept; a file that couldn't be
  read found only by its whole name in quotes.
- **SC-002**: Changing one row's expectation fails the test with that
  one difference in its table.
- **SC-003**: Every one of the 31 rows (28 files, 3 made) runs in the
  one test, and every one of the 28 files on the real services.
- **SC-004**: `make check` and every CI check pass, `household_stack`
  with its corpus step included.

## Assumptions

- Each row's stand-in text stands for what Open WebUI would take out of
  the file; only the stack step sees the real extractor.
- The stack's model is the stub, so a picture's reading on the stack
  holds none of its words; only whether it is read is real there.
- The repository holds the stack jobs at 12, so the corpus's stack step
  joins `household_stack`, whose start already has Open WebUI and
  Paperless.
- A real photo from the owner's phone is tried on his install and never
  committed (ADR 0003).

## Clarifications

### Session 2026-12-21

Nothing more was asked of the owner. Each answer is the most
conservative reasonable one; the pull request lists them as his to
change.

- Q: Where do the fixtures live? → A: `fixtures/files/` at the
  repository's root, so the gateway's tests and the CLI's stack tests
  both read them.
- Q: Are the fixtures made in CI or committed? → A: Made by
  `scripts/file-corpus.py` and committed with their hashes; CI checks
  the hashes and needs no Python or image libraries.
- Q: How big may the corpus get? → A: 256 KB a file, 2 MB in all; the
  300-page scan the OCR spec needs is made by its test at run time.
- Q: Where does the real-services step run? → A: In `household_stack`;
  Paperless reads the four scans and one typed PDF, not every file, to
  keep the group's time bounded.
- Q: Where are photos' locations? → A: Public places only, with times
  and camera names invented.

### Session 2026-12-22

spec kit's clarify step was run again over this spec on the owner's
"Rerun them". Its scan found no open question whose answer would change
what is built or how it is tested: the remaining choices are the
test-infrastructure ones above, already answered conservatively. No
question was asked.

## Not in this spec

The store, the converter, OCR, metadata, `files.keep`, `files.convert`
and removing Paperless are later specs; each turns some rows' `today`
into what their `later` says.
