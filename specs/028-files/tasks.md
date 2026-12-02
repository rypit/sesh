---
description: "Task list for feature 028: files in and out"
---

# Tasks: Files in and out

**Input**: `specs/028-files/` (spec, research, plan)

**Tests**: required (constitution X); each is written before the code it checks.

## Slice 1: files in

- [x] T001 ADR `docs/decisions/0036-files.md`; `data-model.md` and `contracts/connector.md`. `sesh-core`: `FilesSettings` (the wait, sizes, per-person count), `files` in `CONNECTOR_NAMES`, `SCHEMA_VERSION` 8, with tests. `gateway.sql` and `steps/8.sql`: the `files` table.
- [x] T002 Tests first (the fake Open WebUI grows file routes), then `webui_chats.rs`: a chat's files, a file's record, bytes and extracted text, the owner's file list; another person's key gets nothing. `webui.rs`: the key's allow-list, and the doctor's check of it.
- [x] T003 Tests first, then `files/mod.rs` and `files/store.rs`: entries in memory and in Postgres; a reference works only for its owner; an entry whose file is gone is dropped with its index item.
- [x] T004 Tests first, then `model.rs` (the purposes `read-image` and `describe-file`) and `files/read.rs`: an image read as an image; a document's text described; the reply split into its parts as untrusted text; unreadable kinds and sizes; the context limit; the result indexed as kind `file`.
- [x] T005 Tests first, then `relay.rs` and `files/block.rs`: every image and file part removed; the conversation's files found as the owner; the wait; the block's wording, with names cleaned; a temporary chat; nothing from another person's chat.
- [x] T006 Tests first, then `connectors/files.rs`: `list` and `read` as the contract; effects; the audit row without a name or text; negative tests for another person's reference; the registry and connector tests.
- [x] T007 The eval: the fakes' file routes, `file-fact` and `inject-files`, the stub's scripts; suite version bumped.
- [x] T008 `crates/sesh-cli/tests/stack/files.rs` (`files_stack`) and its CI job: a document and an image sent in the real interface's way, read and answered from; no image bytes at the runtime; found by `library.search`; another person refused; deleted in Open WebUI, gone for the agent.
- [x] T009 The architecture document, `AGENTS.md`, the README. `make check`; images; the stack tests one at a time.

## Slice 2: files out

- [ ] T010 `files.write` (plain text, Markdown, CSV) and its upload as the owner; limits per turn and in size; policy rows and `CONFIRMS`.
- [ ] T011 `files.give` and the hand-over: the relay adds Open WebUI's `files` event for hand-overs it recorded, and drops any other; a reference not yet among the person's files is added first.
- [ ] T012 `refs.rs`: a file's reference wherever one is taken (`docs.upload`, `browser.upload`), with that use's approval behaviour.
- [ ] T013 A scheduled run's and a task's post carries the file; its notification names none.
- [ ] T014 The eval's hand-back task; `files_stack` grows the round trip; documents.

## Slice 3: made documents and the operator

- [ ] T015 Research: the PDF and spreadsheet writers. `files.make`: a PDF from headings, paragraphs, lists and tables; a spreadsheet from tables; no active content; a formula-shaped cell stored as text.
- [ ] T016 `sesh files list|remove <owner>`; the age limit and its sweep; `sesh doctor`.
- [ ] T017 Documents; `make check`; the stack tests.

## Dependencies

In order within a slice. Slice 2 needs slice 1 merged; slice 3 needs slice 2.
