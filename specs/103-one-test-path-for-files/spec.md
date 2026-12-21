# Feature Specification: One test path for every kind of file

**Feature Branch**: `claude/project-thread-tnq7uc`
**Created**: 2026-12-21
**Status**: Draft
**Input**: The owner, 2026-12-18, on unifying `docs` and `files`: "Images, documents, etc all tested the same". Shown the plan ("sesh: one feature for documents and files", step 1: the test files and one test path, run against today's `files` and `docs`) and asked whether to write that first spec, 2026-12-21: "Yes".

## Why

`files` and `docs` are tested apart, each with a few files made up for
the test at hand: a text file here, a PNG of eight bytes there. Nothing
shows, for each kind of file a person sends, what sesh does with it
today. So nothing shows the gaps the plan sets out to close: a phone's
HEIC photo stored but never read, a scanned PDF sent in a chat never
read although `docs` could have read it, a document filed in `docs`
that `library.search` can't find.

The plan merges the two into one feature with its own store, its own
reading (OCR included) and metadata kept from each file. Every one of
those steps changes what happens to some kinds of file. This spec comes
first so each later step is measured on the same files, by the same
test, and shows as rows that change from what is true today to what
the plan wants.

The owner's words that bear on it, 2026-12-18: "I'd like sesh to own
these files and to move away from openwebui. Also of possible for
uploaded files we should store their meta data such as creation time
and exif data such as location info etc", and "Also for pdf uploads or
large docs, I'd like to ocr them if possible". This spec changes no
behaviour; it records today and names what each later spec should
change.

## User stories

### US1: One table says what happens to each kind of file (P1)

A developer opens one file and reads, for every kind of file in the
corpus, what sesh does with it today: stored, read or not and why,
what text comes back, whether search finds it, whether `docs` takes it.

**Independent test**: the corpus manifest lists every fixture with its
expected results, and the corpus check (FR-002) agrees with the
directory.

### US2: Every file takes the same steps in one test (P1)

One feature-tier test takes every fixture, picture or document, through
the same steps and checks each row's expected results. A new kind of
file is one new row and no new test code.

**Independent test**: `every_file_in_the_corpus_takes_the_same_path`
passes on main as it stands, and fails with a table of differences when
a row's expectation is changed.

### US3: The same rows on the real services (P2)

A stack group sends the same files through the real Open WebUI and the
real Paperless, so what their extraction and OCR really give is
recorded, not what a fake was told to say.

**Independent test**: `household_stack`, with its new corpus step, passes in CI.

## Edge cases

- A step that fails for one row doesn't stop the rows after it; the
  table names every difference.
- Open WebUI may keep only a name's last part: the stack step matches a
  file by its whole cleaned name or its last part.
- A row without `real` (a new row, or before the stack step's first
  run) is printed by the stack step and not checked there.
- The real extractor and OCR change with their versions: `real` is
  written again in the pull request that moves a pin.
- Paperless's OCR is slow: the stack step waits up to five minutes for
  the five files it files, and records which it found.

## Clarifications

### Session 2026-12-21

The owner said yes to writing this spec and asked nothing more about
it. Each choice below is the most conservative reasonable one, with its
reason; the pull request lists the ones that are his to change.

- Q: Where do the fixtures live? → A: `fixtures/files/` at the
  repository's root, with `fixtures/files/corpus.toml`. Reason: the
  gateway's feature tests and the CLI's stack tests both read them.
  Alternative: inside `crates/sesh-gateway/`, with the stack test
  reaching across crates.
- Q: Made by a script, or committed? → A: Both. `scripts/file-corpus.py`
  makes every fixture from made-up content (Python with Pillow and
  pillow-heif for pictures, python-docx, openpyxl and python-pptx for
  Office files, the standard library for the rest),
  and the files are committed with their SHA-256 in the manifest. CI
  checks the manifest and the hashes; it doesn't run the script.
  Reason: no new tools in CI, and a fixture can't change unseen.
  Alternative: make them in CI on every run.
- Q: How big may the corpus get? → A: No fixture over 256 KB and
  under 2 MB in all. The 300-page scan the OCR spec needs is made by
  its test at run time, not committed.
- Q: What stands in for Open WebUI's text extraction at the feature
  tier? → A: Each row says what the fake Open WebUI returns as a file's
  text (`webui_text`), as the feature tests do today. That is a stand-in;
  US3 records what the real extractor gives.
- Q: Where do the real services run? → A: A step in `household_stack`,
  whose start already has Open WebUI and Paperless. The repository
  holds the stack jobs at 12 (`the_stack_jobs_are_the_groups`), and
  there are 12, so a new check joins a group. Paperless reads the four
  scans and one typed PDF, not every file, to keep the group's time
  bounded. Alternative: `household_work_stack`, already the longest.
- Q: Where is a photo's location made up? → A: At public places only
  (a harbour, a square), with times and camera names invented. No
  fixture comes from a person's own phone (ADR 0003). A real upload from
  the owner's phone is tried on his install and not committed.

## Requirements

- **FR-001**: `fixtures/files/corpus.toml` holds one row per fixture:
  its id, file name, the kind it is sent as, its group (picture, text
  document, scan, made, hostile), how it was made, and its SHA-256.
  Each row says what happens today:
  - in a chat (`files`): its state (read or unread) and, when unread,
    the gateway's reason, as `files.list` says it;
  - words its text must hold when read, and words `library.search`
    finds it by;
  - whether `docs.upload` files it or refuses it, and with what words;
  - the photo metadata the file holds (time taken, its zone, place),
    which no step keeps today.
  Each row also says what the plan wants later and which step of the
  plan changes it (`later`, free text read by people, not by the test).
- **FR-002**: A check fails when a file in `fixtures/files/` has no row,
  a row has no file, a hash differs, a fixture is over 256 KB, or the
  corpus is over 2 MB.
- **FR-003**: Every fixture is made by `scripts/file-corpus.py` from
  made-up content; names, places, people and numbers are invented, and
  coordinates are those of public places. No fixture holds anyone's
  data (ADR 0003).
- **FR-004**: The corpus covers at least the groups in `data-model.md`:
  pictures (PNG, JPEG with and without GPS and time zone, HEIC, WebP,
  GIF, a photo of a printed page), text documents (PDF with text,
  DOCX, ODT, XLSX, PPTX, RTF, Markdown, CSV, plain text), scans
  (a one-page scanned PDF, a PDF of one typed and one scanned page, a
  rotated scan, a TIFF), made (what `files.write` and `files.make`
  produce, made by the test itself), and hostile (a picture whose text
  is an instruction, a PDF with JavaScript, a DOCX with a macro, a
  PNG that claims huge dimensions, PNG bytes sent as a PDF, a name
  like a path with control characters, an empty file, a ZIP).
- **FR-005**: `every_file_in_the_corpus_takes_the_same_path`, in
  `files`' feature tier, takes each row through the same steps, as one
  person (Ana), and checks the row:
  1. it arrives as an upload in the fake Open WebUI, with its kind and
     `webui_text`;
  2. `files.list` shows it, its name cleaned as `block::name` cleans it;
  3. the deferred read runs, with the fake model's reading for that row;
     its state and reason are the row's;
  4. when read, `files.read` returns text holding the row's words; a
     photo's time taken, zone and place are in neither its entry nor its
     reading (no step keeps them today);
  5. `library.search` with kind `file` finds it by the row's words or
     its name;
  6. another person's agent (Ben's) gets no file for its id from
     `files.read` and `files.ref`;
  7. `files.ref` then `docs.upload` files it or refuses it as the row
     says (Paperless faked as in `docs`' tests);
  8. `files.give` hands it over;
  9. no fixture's name, words or text is in the audit log.
- **FR-006**: The test checks every row before it fails, and fails
  with one table of differences (row, step, expected, found), so a
  change shows all it changes at once.
- **FR-007**: A row for a made file names the action and arguments
  that make it; the test makes it, then takes it through the same
  steps from step 2.
- **FR-008**: A step of `household_stack` sends every fixture through
  the real Open WebUI (as a person's upload) and the scans and the typed
  PDF that `docs` takes through the real Paperless, and checks the
  manifest's `real` results: what reading gave, and whether
  `docs.search` finds it after Paperless's OCR. A row without `real` is
  printed, with the line to write, so its first run says what to fill
  in; `SESH_CORPUS_RECORD=1` prints every row without checking.
- **FR-009**: No behaviour of `files`, `docs` or the core changes.
  Only tests, fixtures, the manifest, the script and the fakes' answers
  change.

## Success criteria

- **SC-001**: `every_file_in_the_corpus_takes_the_same_path` passes on
  main with today's gaps written as rows: HEIC, WebP, GIF and TIFF
  stored but not read in a chat; a scanned PDF not read in a chat;
  a document filed in `docs` not found by `library.search`; no photo
  metadata kept; a file that couldn't be read found by
  `library.search` only by its whole name in quotes, not by a word of
  it (`"photo.heic"` finds it, `photo` doesn't).
- **SC-002**: Changing one row's expectation fails the test with that
  one difference in its table.
- **SC-003**: `make check` and `household_stack` pass in CI.

## Not in this spec

The store, the converter, OCR, metadata, `files.keep`, `files.convert`
and removing Paperless are later specs; each flips some rows' `today`
to what their `later` says.
