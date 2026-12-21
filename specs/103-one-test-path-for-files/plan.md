# Plan: One test path for every kind of file

**Spec**: `specs/103-one-test-path-for-files/spec.md`
**Data model**: `specs/103-one-test-path-for-files/data-model.md`

## Where

- `fixtures/files/`: the committed fixtures and `corpus.toml`.
- `scripts/file-corpus.py`: makes every fixture from made-up content
  and writes its row's `file`, `kind`, `sha256` and `made_by`; the
  expectations are written by hand. Pictures with Pillow and
  pillow-heif (EXIF through Pillow's `Image.Exif`); DOCX, XLSX and
  PPTX with python-docx, openpyxl and python-pptx; PDFs, ODT, RTF and
  ZIP with the standard library (`zipfile` and hand-written PDF
  objects). Office files' dates and archive members' times are fixed.
  Run by a developer, never by CI.
- `crates/sesh-gateway/src/core/testing/corpus.rs`: reads the
  manifest (`toml`, already a dependency) into rows; the corpus check
  (FR-002); a test's table of differences (FR-006). Test-only
  (`#[cfg(test)]`), shared by any feature's tests.
- `crates/sesh-gateway/src/features/files/corpus_tests.rs`:
  `every_file_in_the_corpus_takes_the_same_path`, on a world with
  `files`, `library` and `docs` and the fake model serving
  `sesh-vision`, its replies chosen per row from `reading`, and a
  stand-in Paperless that files whatever `docs` sends it.
- `crates/sesh-gateway/src/core/testing/fakes.rs`: the fake router's
  `chat_by`, a reply chosen by what the request holds (a picture's own
  bytes, a document's words), before its one fixed reply.
- `crates/sesh-cli/tests/stack/files_corpus.rs`, called from
  `household_stack`: sam uploads every fixture to Open WebUI; the
  gateway reads them; the scans and the typed PDF are filed in
  Paperless and searched after its OCR. A row's `real` is checked; a
  row without one is printed as the line to write.

## How a row runs

One loop over the rows, each step a function that returns what it found;
the loop compares it with the row and collects differences, so a step
that fails for one row still runs for the next. Made rows are made by
calling their `make` action as Ana's agent, then join the loop at
step 2.

The fake Open WebUI's upload already takes a file's text
(`upload(user, name, kind, bytes, text)`); the row's `webui_text` goes
there. Ben is the second person of every world (`B1`).

## Not changed

No behaviour of `files`, `docs`, `library` or the core changes; no
component boundary, scope, approval rule or threat-model mitigation:
no ADR. No stack group is added (the jobs stay at 12), and CI's matrix
and `AGENTS.md` are unchanged.

## Risks

- A fixture that Pillow or a newer Python writes differently would
  change its hash. The committed file is the truth; the script is how
  it was made, and remaking it is a change reviewed like any other.
- The real Open WebUI's extractor and Paperless's OCR change with their
  versions; `real` is re-recorded when a pin moves, in the same pull
  request.
