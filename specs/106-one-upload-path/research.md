# Research: One path for every file in sesh

## R1. Where the bytes live

- **Decision** (the owner's, 2026-12-22): a volume only the gateway
  mounts (`gateway-data`, at `/var/lib/sesh/files`), one folder for each
  owner (the first 32 hex digits of the SHA-256 of the owner's id) and
  one file for each entry, named by its id. The core reaches it
  (`core/blobs.rs`), never a feature: a feature that declares `shelf`
  asks `cx.files` to save, load or drop a file's bytes, and the core
  picks the folder from the transaction's owner, so another owner's id
  finds nothing. A file is written beside its name and renamed into
  place, so a read never sees half a file.
- **Rationale**: the bytes stay out of the database and its dumps, so
  Postgres keeps its memory for the index and the rows; the volume is
  backed up like every data volume (`sesh backup` pauses the volume's
  writer, the gateway, while it copies it). The owner check is the
  folder plus the entry under row-level security: a read starts from an
  entry the owner can see.
- **Costs**: a file and its row can't change in one transaction. An
  entry is written in the action's transaction and its bytes beside it;
  bytes left without an entry (a transaction that didn't commit) are
  removed by the feature's housekeeping after an hour. Removing a file
  drops its bytes after its row.
- **Alternatives**: a `files_bytes` table in the gateway's database
  (the first build; the owner chose against it); keeping Open WebUI as
  the store (the owner's "move away from openwebui" rules it out).

## R2. The reader: sesh-built, in Rust, around adopted tools

- **Decision**: `crates/sesh-converter`, a `tiny_http` server in its own
  image (`debian:trixie-slim` with `tesseract-ocr`, `tesseract-ocr-eng`,
  `tesseract-ocr-osd`, `poppler-utils`, `libimage-exiftool-perl`,
  `libarchive-zip-perl`, `libheif-examples`,
  `libheif-plugin-libde265`). It takes office files apart itself
  (`zip` and a small XML text walk), decodes pictures with `image`
  (whose limits refuse a decompression bomb before its pixels are
  allocated), and runs `pdfinfo`, `pdftotext`, `pdftoppm`, `tesseract`,
  `exiftool` and `heif-dec` for the rest.
- **Rationale**: Rust keeps the constitution's language rule without an
  amendment; Debian trixie's Pandoc (3.1.11) reads no XLSX or PPTX (its
  readers came in 3.8.3), so a Pandoc-based reader would still need
  sesh's own code for two of the five office kinds; LibreOffice is
  about 600 MB and is only needed for exports, a later spec.
- **Alternatives**: Gotenberg (exports only, no OCR or extraction);
  Apache Tika (a JVM, about 400 MB, and still no OCR without Tesseract);
  Paperless kept for OCR (its admin login and second search stay).

## R3. The converter's sandbox

- **Decision**: its own internal network `convert` with only the
  gateway; `read_only`, a `tmpfs` scratch, `cap_drop: [ALL]`,
  `no-new-privileges`, 1 GB of memory, 256 processes, user 65534; each
  request in a fresh directory removed after; every tool run with a
  deadline and killed past it; the request body capped at 26 MB and the
  reply's text at 4 MB.
- **Rationale**: the same shape as the executor's (ADR 0044) and the
  browser's (ADR 0050) sandboxes; a file is hostile content.

## R4. Reading in batches

- **Decision**: a PDF is read `batch_pages` (10) pages per deferred job:
  `pdftotext` per page, and for a page with fewer than 16 letters,
  `pdftoppm` at 200 dpi, Tesseract's orientation check (turned upright
  when it is sure), then Tesseract. The entry is `reading` with
  `pages_read` of `pages` until the last batch; `max_pages` (500) caps
  it. A picture: decoded, its first frame re-encoded as JPEG at most
  2048 px on a side for `read-image`, and Tesseract over it; its text is
  the model's, or the OCR text when the model found none.
- **Rationale**: a chat never waits on a scan; a failed batch is
  retried by the deferred queue from where it stopped.

## R5. Facts

- **Decision**: `exiftool -json -n` with a fixed tag list
  (`DateTimeOriginal`, `OffsetTimeOriginal`, `CreateDate`, `Make`,
  `Model`, `ImageWidth`, `ImageHeight`, `GPSLatitude`, `GPSLongitude`,
  `Author`, `Creator`, `PageCount`); the converter maps them to the
  contract's names, the gateway parses each into a type and drops any
  value that fails. Stripping runs `exiftool -gps:all= -xmp:geotag=
  -o -` and checks the result carries no `GPSLatitude`.
- **Rationale**: ExifTool reads JPEG, HEIC, WebP, TIFF, PNG, PDF and
  OOXML/ODF properties with one tag list; a fixed list keeps maker notes
  and free text out.

## R6. What goes with Paperless

Its compose service and `redis-paperless`; volumes `paperless-data`,
`paperless-media`, `redis-paperless-data`; networks `docs`,
`paperless-db`, `paperless-redis` (and their rows in `layout.rs`); the
`paperless` database and role (`deploy/postgres/gateway.sql`,
`SERVICE_DATABASES`, `pg_hba.rs`); the secrets `PAPERLESS_DB_PASSWORD`,
`PAPERLESS_SECRET_KEY`, `PAPERLESS_ADMIN_PASSWORD`,
`REDIS_PAPERLESS_PASSWORD`; its backup entries; doctor's and `up`'s
checks; the `docs` feature, its fake, its eval task `inject-docs` and the
stub's scripted docs calls; the component map's row; the architecture
document and diagram.
