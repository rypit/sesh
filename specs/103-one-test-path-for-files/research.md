# Research: One test path for every kind of file

Read from the code at main b382f46 and from CI runs of PR 246,
2026-12-21.

## R1. Where the fixtures live

- **Decision**: `fixtures/files/` at the repository's root.
- **Rationale**: the gateway's feature tests and the CLI's stack tests
  both read them, by `CARGO_MANIFEST_DIR/../../fixtures/files`.
- **Alternatives considered**: inside `crates/sesh-gateway/` (the stack
  test reaches across crates); per-feature copies (two corpora drift).

## R2. Made in CI, or committed

- **Decision**: made by `scripts/file-corpus.py`, committed with their
  SHA-256 in the manifest; CI checks the hashes only.
- **Rationale**: CI needs no Python or image libraries, and a fixture
  can't change unseen. Office files' and Pillow's PDFs aren't byte-stable
  between runs, so the committed file is the truth.
- **Alternatives considered**: made in CI each run (new tools in CI,
  unstable bytes).

## R3. What stands in for Open WebUI's text extraction

- **Decision**: each row's `webui_text`, handed to the fake Open WebUI
  as the existing feature tests do.
- **Rationale**: the gateway asks Open WebUI for a document's text; the
  feature tier has no Open WebUI. The stack step records the real one.
- **Alternatives considered**: running a text extractor in the feature
  test (a second, different extractor proves nothing about Open WebUI's).

## R4. Where the real services run

- **Decision**: a step in `household_stack`.
- **Rationale**: `the_stack_jobs_are_the_groups` holds the jobs at 12,
  and there are 12; `household_stack`'s start has Open WebUI and
  Paperless and was the shorter of the two household groups.
- **Alternatives considered**: a group of its own (over the limit);
  `household_work_stack` (already the longest).

## R5. What the real services gave

From `household_stack`'s first full run on PR 246:

- Open WebUI refuses an empty upload ("The content provided is empty").
- Open WebUI takes text out of a ZIP, and reads the macro-enabled DOCX
  without its words.
- Paperless's OCR refused a TIFF with no resolution; a scanner writes
  one, so the fixture now says 100 dpi, and Paperless reads it.
- Paperless's OCR finds the scanned, mixed and TIFF scans by their
  words, but not the scan turned a quarter.
- An unread file is found by `library.search` only by its whole name in
  quotes: the index's text search takes `photo.heic` as one word.
