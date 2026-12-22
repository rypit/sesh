# 0102. sesh keeps and reads every file itself; Paperless goes

- **Status**: Proposed
- **Date**: 2026-12-22
- **Feature**: specs/106-one-upload-path
- **Supersedes / Amends**: amends ADR 0036 (a file's bytes are kept in
  sesh's own store and read by the converter; Open WebUI keeps only the
  copy the person sees, and is never asked for a file's text) and ADR
  0008 (Paperless is no longer part of sesh: the `docs` feature, its
  service, database, Redis, credential and secrets go)

## Context

A person's files reached sesh two ways: a file sent in the chat stayed
in Open WebUI, which the gateway asked for its bytes and its extracted
text; a document filed with `docs.upload` went to Paperless-ngx, which
held it, ran OCR and searched it. Two stores, two readers, two ways to
find a thing, and two services to run, back up and rotate. Open WebUI's
text extraction has no OCR, reads only the first part of a long file
and drops a photo's metadata; Paperless reads well but holds a second
copy under a second identity. specs/103 measured both over a corpus of
real kinds of file. The owner asked for one path for every file sent to
sesh, owned by sesh, that keeps a photo's metadata and OCRs scans and
long PDFs.

## Decision

1. **sesh keeps the bytes.** Every file entered in `files` (sent in the
   chat, written, made, passed by another feature) has its bytes in
   `files_bytes` (owner, forced row-level security, deleted with the
   file). A sent file is copied once, by deferred work, from the chat
   app; `files.stored` (Open WebUI's id) is optional and set only for a
   file the person can see there. The shelf seam loses `text` and the
   `extract` flag: nothing asks Open WebUI for a file's text again.
2. **One reader: the converter.** `sesh-converter`, a Rust binary
   sesh builds, adopts Tesseract, Poppler, ExifTool and libheif. It is
   untrusted: it holds no secret, has a read-only root, a fresh scratch
   directory per request, no network but `convert` (shared with the
   gateway alone), and runs nothing a file holds. It serves `POST
   /read` and `POST /strip` (specs/106 contracts/converter.md). The
   gateway reaches it only through `core/seams/converter.rs`, which
   keeps a fixed set of typed fields under a byte limit and a deadline,
   and maps its refusals to the gateway's own words. A feature reaches
   it through `cx.files` (`read_bytes`, `strip`).
3. **Reading in batches.** A PDF is read 10 pages at a time (its text
   layer, else OCR), up to 500 pages; a file with pages left is shown
   as reading. A picture's converter-made JPEG goes to the vision alias
   with its OCR text beside it. A chat turn never waits on a read.
4. **A photo's facts are kept; its place is never shown.** Time taken
   with its zone, camera, size, author and created time go in columns
   and in what the agent sees; latitude and longitude are kept but are
   in no summary, index entry, audit row or log, and are stripped from
   a picture before its bytes leave sesh for another tool. No place
   name is looked up.
5. **Keep replaces filing.** `files.keep {id | ref, title?, tags?}`
   marks a file kept, under a title and tags it is found by; a kept file
   is never removed for its age. The `docs` feature, its fake, its eval
   task and Paperless's service, Redis, database, role, volumes,
   networks, credential and secrets go. As sesh is built as if fresh
   (ADR 0043 d30), nothing is migrated from Paperless.

## Consequences

- One store, one reader, one search: a scan, a long PDF and a photo are
  read the same way whether they came from the chat, the browser or an
  agent.
- The stack runs one small container in place of Paperless, its Redis
  and its database; backups shrink to the gateway's database for files.
- File bytes now live in Postgres. At up to 25 MB a file and 5,000
  files a person this fits the reference Mac, and grows the gateway's
  backup.
- The converter's image carries Poppler (GPL) and ExifTool among its
  Debian packages; sesh builds it locally and doesn't publish it.
- Open WebUI still shows the person's uploads in their chats; leaving
  Open WebUI entirely is a separate decision.

## Alternatives considered

- **Keep Paperless as the store and reader**: good OCR, but a second
  identity, service and database per install, and no photo metadata.
- **Open WebUI's extraction with an OCR engine added**: still reads
  only part of a long file and is configured outside sesh.
- **Apache Tika or Unstructured as the reader**: broader, but a JVM or a
  large Python image for the kinds sesh reads; the converter adopts the
  same underlying tools with a small, typed contract.
- **Files on a volume instead of in Postgres**: one more place to back
  up and to scope by owner; rows inherit row-level security for free.
