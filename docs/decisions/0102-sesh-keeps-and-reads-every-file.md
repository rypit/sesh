# 0102. sesh keeps and reads every file itself; Paperless goes

- **Status**: Proposed; amended by 0117
- **Date**: 2026-12-22
- **Feature**: specs/106-one-upload-path
- **Supersedes / Amends**: amends ADR 0036 (a file's bytes are kept in
  sesh's own store and read by the converter; Open WebUI keeps only the
  copy the person sees, and is never asked for a file's text) and ADR
  0008 (Paperless is no longer part of sesh: the `docs` feature, its
  service, database, Redis, credential and secrets go)
- **Amended by**: ADR 0113 (the gateway's volume is mounted at `/var/lib/sesh` and also holds each person's folder, a directory named by the same rule under `folders/`; the files a person sends stay under `files/`)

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

1. **sesh keeps the bytes, on its own volume.** Every file entered in
   `files` (sent in the chat, written, made, passed by another feature)
   has its bytes on a volume only the gateway mounts (`gateway-data`),
   in a folder for its owner (the first 32 hex digits of the SHA-256 of
   the owner's id) under its entry's id. Only the core names a path
   (`core/blobs.rs`); a feature that declares `shelf` saves, loads and
   drops bytes through `cx.files`, which takes the owner from the
   transaction, never an argument. The entry, its state, text and facts
   stay in Postgres under forced row-level security, and a read starts
   from an entry the owner can see. A file is written beside its name
   and renamed into place; bytes left with no entry (a transaction that
   didn't commit) are removed by the feature's housekeeping after an
   hour, and a removed file's bytes go with its entry. A sent file is copied once, by deferred work, from the chat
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
  and its database; a file's bytes are backed up from the gateway's volume.
- File bytes live on the gateway's volume, so the database and its
  dumps stay small. `sesh backup` copies the volume as it does every data
  volume, with the gateway paused, and `sesh restore` puts it back. A
  file's bytes and its entry can't change in one transaction, hence the
  hourly clean-up of bytes with no entry.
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
- **Bytes in Postgres** (`files_bytes`, the first build): one
  transaction for a file and its bytes and row-level security for free,
  but every file in the database, its memory and its dumps. The owner
  chose the volume on the pull request (2026-12-22).
