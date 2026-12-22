# Implementation Plan: One path for every file in sesh

**Branch**: `claude/project-thread-tnq7uc` | **Date**: 2026-12-22 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `specs/106-one-upload-path/spec.md`

## Summary

`files` becomes the one feature for every file a person has. Its bytes
move into sesh's own store (the gateway's volume, a folder for each owner, beside the
owner policy); a chat upload is copied in the first time sesh sees it,
and Open WebUI is reached afterwards only to learn that the person
deleted a file and to show a handed-over one. A new untrusted
component, the **converter** (`sesh-converter`, a small Rust server in
its own container with Tesseract, Poppler, ExifTool and libheif and no
network), reads every file: text and office documents, PDF pages with
OCR where a page has no text, and pictures turned into a JPEG for the
model that reads images, with OCR beside it; it also returns a fixed
set of facts (when and where taken, camera, size, author, pages) and
takes the location off a photo that leaves sesh. `files.keep` (a title
and tags, exempt from the age limit) replaces `docs.upload`, and the
`docs` feature and Paperless are removed. The corpus from specs/103 runs
through the new path at the feature tier (the converter faked) and the
stack tier (the real one).

## Technical Context

**Language/Version**: Rust (stable, `#![forbid(unsafe_code)]`) for the gateway, the CLI and the converter.
**Primary Dependencies**: the gateway's own (`tokio-postgres`, `reqwest`, `serde_json`); the converter: `tiny_http`, `serde_json` (both already in the workspace), `image` (PNG, JPEG, GIF, WebP, TIFF decoding with its limits) and `zip` (reading OOXML and ODF parts), plus Debian's `tesseract-ocr` (with `eng` and `osd`), `poppler-utils`, `libimage-exiftool-perl` and `libheif-examples`, inside the converter's image only.
**Storage**: Postgres: `files` gains columns (state `reading`, pages, kept, title, tags, facts, sha256) and `stored` becomes optional; each file's bytes are a file on the gateway's own volume (`gateway-data`), in a folder for its owner. Paperless's database, role and volumes go.
**Testing**: `cargo test`: the converter crate's own tests over the corpus (the parts that need no outside tool), the files feature's tests and the corpus test with a fake converter, the conformance walk; the stack tier in CI (`household_stack` runs the real converter over the corpus).
**Target Platform**: Linux containers (the reference Mac runs them in Docker).
**Project Type**: the gateway (web service), a new sandboxed service, the stack.
**Performance Goals**: a chat turn never waits on a read; one OCR batch of 10 pages in about a minute on a laptop CPU.
**Constraints**: 25 MB a file (the limit that holds today), 50 million pixels a picture, 500 pages a file, 120 s a batch; the converter has no network but the gateway's internal one, no secrets, a read-only root and a fresh scratch directory per request.
**Scale/Scope**: up to 5,000 files a person (today's setting).

## Constitution Check

- **I. The control plane is the only trusted zone**: the converter is untrusted: it holds no secret, the gateway trusts nothing it says beyond a fixed set of typed fields and text it stores as untrusted, maps its refusals to its own words, and caps every reply. PASS.
- **II. One way out**: agents reach files only through the gateway's tools; the converter is reached only by the gateway, on an internal network. PASS.
- **III. Agents never see secrets**: removing Paperless removes its admin credential from the gateway; the converter has none. PASS.
- **IV. Per-user isolation**: entries are owner-scoped rows under forced row-level security, like every feature table, and bytes sit in a folder the core picks from the transaction's owner, never from an argument; another owner's id answers as unknown; the converter sees bytes only, never an owner. PASS.
- **V. Side effects need approval**: `files.keep` changes only the person's own files and asks nothing, as `docs.upload` didn't; a photo leaving sesh for another tool still goes through that tool's own approval, now without its location. PASS.
- **VI. Agent-authored content never becomes trusted implicitly**: OCR text, extracted text and metadata are stored as untrusted text; the converter runs nothing in a file (no macros, no PDF JavaScript, no network). PASS.
- **VII. Local-first**: OCR and reading move from Paperless to another local container; no place name is looked up outside. PASS.
- **VIII. Adopt before build**: the converter adopts Tesseract, Poppler, ExifTool and libheif and builds only the glue; it is one component, reached by one module (`core/seams/converter.rs`), added to the component map. Paperless and its module (`features/docs/client.rs`) leave the map. PASS, with an ADR.
- **IX. Swappable inference**: pictures still go to the `sesh-vision` alias. PASS.
- **X. Every guarantee is executable**: the corpus test, the conformance walk, negative tests for another owner's bytes, a test that no read asks the chat app for text, and a stack check that the converter has no route out. PASS.

ADR 0102 records the new component, the new store and Paperless's removal (AGENTS.md step 3).

## Decisions

### D1. The bytes are on the gateway's volume (FR-001 to FR-003)

Each file's bytes are a file on the volume only the gateway mounts
(`gateway-data`), in a folder for its owner that the core picks from the
transaction's owner (`core/blobs.rs`, reached through `cx.files`); the
entry stays in `files` under the owner policy. (The first build kept
them in a `files_bytes` table; the owner chose a volume on the pull
request, 2026-12-22.) `files.stored` (Open WebUI's id)
becomes optional: a sent file keeps the chat app's id, to know when the
person deletes it and to show it again; a made or passed file gets one
only when it is handed to the person. The shelf seam loses `text` and
the `extract` flag: nothing asks the chat app for a file's text again.
See [research.md](research.md) R1.

### D2. The converter is a seam like the executor's (FR-004 to FR-006)

`crates/sesh-converter` (a binary) serves `POST /read` and `POST /strip`
on port 8000 of an internal network `convert` that only the gateway
shares. The gateway's `core/seams/converter.rs` is the only module that
reaches it; a feature that declares `shelf` reaches it through
`cx.files` (`read_bytes`, `strip`). The converter answers a fixed JSON
shape ([contracts/converter.md](contracts/converter.md)); the gateway
reads it under a byte limit and a deadline and keeps only typed fields.
See R2 and R3.

### D3. One reading pipeline, in batches (FR-004, FR-005)

`files`' deferred work `read` reads one batch: for a PDF, the next
`batch_pages` pages (text layer, else OCR); for a picture, the
converter's JPEG to `read-image` and its OCR text beside it; for any
other kind, its text in one go and `describe-file`. A PDF with pages
left goes to state `reading` and queues the next batch; its text and
index item grow with each. See R4.

### D4. Facts, typed and few (FR-007 to FR-009)

The converter runs ExifTool with a fixed tag list and returns them; the
gateway parses each (a local time `YYYY-MM-DDTHH:MM:SS`, a zone
`±HH:MM`, latitude in -90..90, longitude in -180..180, short text cut to
120 characters) into columns and drops anything else. Coordinates are
never in a summary, the index, the audit log or a log. `FileSource`
hands another feature a picture's bytes through `strip` first. See R5.

### D5. Keep replaces filing (FR-010, FR-011)

`files.keep {id | ref, title?, tags?}` marks the entry kept (adding a
referenced file first, as `give` does) and re-indexes it with the title;
housekeeping skips kept files. The `docs` folder, its registry line, its
fake, its eval task, Paperless's service, Redis, database, role,
volumes, networks, credential, secrets rows, backup entries, doctor
checks and documentation go.

### D6. The corpus checks the new path (FR-014)

`corpus.toml`'s `today` table is rewritten to what this path does (its
`later` notes become the history of specs/103's plan) and the feature
test's fake converter answers each fixture from a new `converter` table
in its row; the stack step drops Paperless and checks the real
converter's results, recorded in `real` from CI's log as in specs/103.

## Project Structure

### Documentation (this feature)

```text
specs/106-one-upload-path/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/converter.md
├── checklists/
└── tasks.md
```

### Source Code (repository root)

```text
crates/sesh-converter/            new: the converter (untrusted)
crates/sesh-gateway/src/core/seams/converter.rs   new: its only seam
crates/sesh-gateway/src/core/refs.rs              cx.files: read_bytes, strip; shelf loses text
crates/sesh-gateway/src/core/seams/webui.rs       shelf loses text and extract
crates/sesh-gateway/src/features/files/           store, read, keep, facts
crates/sesh-gateway/src/features/docs/            removed
crates/sesh-stub-llm/src/fakes/docs.rs            removed
deploy/sesh.Dockerfile, deploy/compose.yaml       converter in, Paperless out
crates/sesh-core/src/layout.rs                    network convert in, docs and paperless-* out
crates/sesh-cli/                                  secrets, backup, doctor, up, eval, stack tests
docs/decisions/0102-*.md, docs/architecture/      ADR, architecture and diagram
```

**Structure Decision**: one new crate for the converter, built into its
own image target from the shared Rust build; everything else is changes
to existing modules.

## Complexity Tracking

| Violation | Why Needed | Simpler Alternative Rejected Because |
|-----------|------------|-------------------------------------|
| A new container | OCR, PDF and HEIC tools must not run in the trusted gateway, and Paperless is going | Keeping Paperless for OCR alone keeps its admin login, two services and a second search |
