# Tasks: One path for every file in sesh

**Input**: Design documents from `specs/106-one-upload-path/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md, contracts/converter.md

**Tests**: test-first, as the constitution asks: each phase's tests are
written and seen failing before its code.

## Format: `[ID] [P?] [Story] Description`

## Phase 1: Setup

- [x] T001 ADR 0102 (`docs/decisions/0102-sesh-keeps-and-reads-every-file.md`) and its row in `docs/decisions/README.md`: the store, the converter, Paperless removed
- [x] T002 Create `crates/sesh-converter` (binary, `#![forbid(unsafe_code)]`), add it to the workspace, `image` and `zip` to the workspace's dependencies

## Phase 2: Foundational (blocking)

- [x] T003 [P] Converter tests over the corpus in `crates/sesh-converter/src/tests.rs`: kind sniffing (PNG named PDF refused, ZIP refused as an archive, empty refused), office text (DOCX, DOCM, ODT, XLSX, PPTX), RTF text, the picture's pixel limit, JPEG out of PNG, WebP, GIF and TIFF
- [x] T004 The converter's reader in `crates/sesh-converter/src/` (`sniff.rs`, `office.rs`, `rtf.rs`, `picture.rs`, `pdf.rs`, `facts.rs`, `tools.rs`, `main.rs`) until T003 passes
- [x] T005 [P] Seam tests in `crates/sesh-gateway/src/core/seams/converter.rs`: a reply's fields typed, unknown fields dropped, a refusal mapped, a reply over its limit refused, a converter down answers unavailable
- [x] T006 The seam (`Converter` trait, the HTTP converter, `NoConverter`), `Seams.converter`, `cx.files.read_bytes` and `cx.files.strip` for a feature that declares `shelf`; `main.rs` reads `SESH_CONVERTER_URL`
- [x] T007 A fake converter in `core/testing/fakes.rs`, answering by a file's SHA-256, wired into the test world

## Phase 3: User Story 1 - sesh keeps every file itself (P1)

- [x] T008 [US1] Tests in `features/files/tests.rs`: a chat file's bytes are copied once; `files.read` and `FileSource` read sesh's copy after the chat app's copy is changed; a made file never reaches the chat app until given; given, it does once; another owner's id is unknown; the chat app is never asked for text; a chat file over the size limit is entered unread with no bytes
- [x] T009 [US1] `schema.sql`: `files_bytes`, `stored` optional, new columns; `store.rs`: bytes in and out
- [x] T010 [US1] `actions.rs`: copy-in on `before_turn` and `list`, write/make/give/ref/remove on sesh's store; the shelf seam loses `text` and `extract` (`core/refs.rs`, `core/seams/webui.rs`, its fake)

## Phase 4: User Story 2 - every file is read one way (P1)

- [x] T011 [US2] Tests: a scan read by OCR, a mixed PDF, a long PDF in batches (`reading`, pages read, searchable as it goes), a HEIC read by the model, a DOCX read by the converter, refusals in the gateway's words
- [x] T012 [US2] `read.rs`: one pipeline through `cx.files.read_bytes`, batches through the deferred queue, settings `batch_pages`, `max_pages`

## Phase 5: User Story 3 - when and where (P2)

- [x] T013 [US3] Tests: the GPS photo's entry holds time, zone and coordinates; the agent's summary has time and zone and no coordinates; a document's created time and author; `FileSource` passes stripped bytes; nothing of a fact in the audit log
- [x] T014 [US3] Facts typed in `core/seams/converter.rs` (`interpret`), stored by `read.rs`, shown in `summary`; `FileSource` strips pictures

## Phase 6: User Story 4 - keep, and docs goes (P2)

- [x] T015 [US4] Tests: keep by id and by reference, title and tags listed and searched, a kept file survives the age limit
- [x] T016 [US4] `files.keep` in `mod.rs` and `actions.rs`; housekeeping skips kept files
- [x] T017 [US4] Remove `features/docs/`, its registry line, `sesh-stub-llm`'s docs fake and scripted docs calls, `inject-docs`, and the eval task that filed with `docs.upload` (now `files.keep`); the browser's words point at `files.keep`
- [x] T018 [US4] Remove Paperless from `deploy/compose.yaml`, `deploy/eval/compose.yaml`, `layout.rs`, `gateway.sql`, `pg_hba.rs`, `secrets.rs`, `backup.rs`, doctor, `up`, `host/fake.rs`, `Makefile` and README; add the converter (compose service, network `convert`, `sesh.Dockerfile` target, CI image, `scripts/dev-images.sh`, `scripts/ci-binaries.sh`, the component map in `tests/principles.rs`)

## Phase 7: The corpus and the stack

- [x] T019 `corpus.toml`: `today` rewritten for this path, `converter` per row; `core/testing/corpus.rs` reads it; `corpus_tests.rs` runs without docs and checks facts and refusals
- [x] T020 `crates/sesh-cli/tests/stack/files_corpus.rs`: no Paperless; the real converter's results recorded and checked; docs calls in `household.rs`, `lifecycle.rs`, `inference.rs`, `support.rs`, `strict.rs` replaced
- [x] T021 Architecture document and diagram (`docs/architecture/`), `AGENTS.md`'s map and features list

## Phase 8: Polish

- [x] T022 `make check` passes locally (fmt, clippy, tests, guards)
- [x] T023 Push; CI green; `real` rows recorded from `household_stack`
- [x] T024 Analyze and checklist (spec kit), fixes folded in

## Phase 9: Bytes on a volume (the owner's answer, 2026-12-22)

- [x] T025 Tests in `core/blobs.rs`: save, load and drop by owner and id; another owner's folder finds nothing; an id or owner that could name another path is refused; a save leaves no half-written file; ids listed for one owner
- [x] T026 `core/blobs.rs` (the volume, one folder for each owner, write and rename) in `Seams`; `cx.files.save_bytes`, `load_bytes`, `drop_bytes` and `saved_ids` for a feature that declares `shelf`; `main.rs` reads `SESH_FILES_DIR`
- [x] T027 Files tests read the bytes from the volume; a removed file's bytes go; bytes with no entry are removed by housekeeping after an hour
- [x] T028 `store.rs` and `schema.sql`: `files_bytes` goes; the entry keeps size and hash; `actions.rs`, `read.rs` and the `FileSource` use `cx.files`
- [x] T029 `deploy/compose.yaml` (volume `gateway-data` at `/var/lib/sesh/files`), `sesh.Dockerfile` (the folder, owned by the gateway's user), the backup's tests (the gateway paused while its volume is copied)
- [x] T030 ADR 0102, the architecture document, `make check`, push, CI green

## Dependencies

Phase 2 blocks every story. US1 blocks US2 (reading needs sesh's
bytes). US3 needs US2's pipeline. US4 is independent of US2 and US3
but shares `actions.rs`, so it follows them. Phase 7 needs all.
