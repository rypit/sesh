# Implementation Plan: Files in and out

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

**Input**: Feature specification from `/specs/026-files/spec.md`

## Summary

The gateway gains a per-person file workspace and a `files` connector.
A file the person attaches in the chat is found in their own chat
record and fetched from Open WebUI as that person; the agent is told
which files came, reads their text through the gateway (extracted by a
new, isolated Tika service), and can write plain files, have the
gateway make a PDF or a spreadsheet, and hand any file back. The
gateway adds a download card to the reply. The person sees and removes
their files on their existing page. No file or image bytes reach the
runtime or a model.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`; no change to the runtime's code

**Primary Dependencies**: new crates in the gateway: `infer` (kind from bytes), `rust_xlsxwriter`, `printpdf`, `pulldown-cmark`; a bundled font (DejaVu Sans). New adopted service: Apache Tika server with Tesseract (`extract`), pinned by digest. Each checked by `cargo deny` or pinned before use (research R3, R7)

**Storage**: a new volume `gateway-files` for bytes; the gateway's Postgres database, schema 7: `files`, `file_grants` (data-model.md)

**Testing**: unit tests beside the code (memory store, fake Open WebUI, fake extractor); a new `files_stack` with the real extractor; `network_stack`, `eval_stack`; a card on a post in `schedule_stack`

**Target Platform**: the sesh stack (Docker Compose, Linux)

**Project Type**: service and CLI

**Performance Goals**: a chat turn with no files costs one extra read of the chat's record at most, and none for a chat that never had files once that is known; a 25 MB file is ingested without being held whole in memory

**Constraints**: gateway 512 MB and read-only but for the new volume; hostile files parsed only in `extract`; no name or content in the audit log, a notification or a log; one module per adopted component

**Scale/Scope**: a household: tens of files a week. About 2,500 lines of Rust and tests. Three slices: (1) the store, the connector's `list`, `read`, `write` and `give`, the card, `sesh files`, the eval tasks; (2) files in from Open WebUI, the extractor service, My files, retention; (3) `make` (PDF and spreadsheet), cards on posts, backup round trip.

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway owns the workspace, decides a file's kind from its bytes and makes every card; hostile files are parsed in `extract`, outside it; the runtime sees references and text only |
| II. One way out | `files` is a gateway connector; the runtime and executor gain no route; `extract` has no route at all but the gateway's pair network |
| III. No secrets to agents | none added; the person's Open WebUI key stays in the gateway |
| IV. Per-user isolation | owner from the calling agent or the grant; Open WebUI is asked as the owner, so a file id alone reaches nothing; negative tests for another person's reference, card, page and agent |
| V. Side effects need approval | `write`, `make` and `give` change only the person's own workspace and chat, like `memory.remember` and `mail.draft`: they don't ask, and offer no rule. Filing and uploading by reference keep their own behaviour. Recorded in the ADR |
| VI. Agent-authored content | file text and names are data: behind the untrusted header, escaped on pages, never a path, never configuration; a made document carries no active content |
| VII. Local-first | extraction and document making are local; nothing leaves the stack |
| VIII. Adopt before build | Tika is adopted for extraction, reached only through `extract.rs`; Open WebUI still only through `webui_chats.rs`; documents are made by small crates rather than a new service (research R7) |
| IX. Swappable inference | no model is added; no image reaches one |
| X. Every guarantee is executable | each FR has a unit, stack or eval test; `inject-files`; the connector rules of AGENTS.md apply to `files` |

**ADR 0033** (written with slice 1): the workspace and the `files`
connector; files in through the person's chat record and key, widening
that key to `/api/v1/files` (amends ADR 0029); the relay removes images
and adds a files message and file cards (amends ADR 0025); the
`extract` service and its network (a new component: the architecture
document, its diagram, `layout.rs` and the component map change with
it).

No gate fails. One complexity to justify, below.

## Project Structure

### Documentation (this feature)

```text
specs/026-files/
├── plan.md
├── research.md
├── data-model.md
├── quickstart.md
├── contracts/
│   ├── connector.md
│   ├── relay-and-cards.md
│   └── pages-and-cli.md
└── tasks.md            (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/sesh-core/src/
├── lib.rs               FilesSettings, CONNECTOR_NAMES, SCHEMA_VERSION 7, upstreams.extract
└── layout.rs            the extract service and its pair network

crates/sesh-gateway/src/
├── files/
│   ├── mod.rs           the store: memory and Postgres, bytes on disk, limits, sweep
│   ├── kind.rs          a file's kind from its bytes; name cleaning
│   ├── ingest.rs        from Open WebUI's chat record and from request images
│   ├── make.rs          PDF and spreadsheet
│   └── grants.rs        card grants
├── extract.rs           seam: the only calls to Tika
├── connectors/files.rs  the connector, its policy rows and effects
├── webui_chats.rs       + a chat's files, a file's content, delete
├── refs.rs              + the workspace source
├── relay.rs             images removed, the files message, cards after the reply
├── schedule/, task/     cards on the gateway's posts
├── pages/files.rs       the card, its download, My files
└── pages/admin.rs       /admin/files

crates/sesh-cli/src/
├── files.rs             sesh files list|add|remove
├── webui.rs             the new pins, file_context off, the key allow-list
├── up/                  step 7, the volume, the extract service, relax and stub
├── doctor/              the files check
└── eval/                file-fact, file-make, inject-files; the harness adds a file

crates/sesh-stub-llm/src/  a fake extractor; the scripts for the three tasks
deploy/                  compose.yaml (extract, gateway-files), postgres/steps/7.sql
docs/                    ADR 0033, the architecture document and diagram, AGENTS.md
```

**Structure Decision**: a `files/` module in the gateway beside
`schedule/` and `task/`, a connector under `connectors/`, and one new
seam module per outside component touched, as the repository already
does.

## Complexity Tracking

| Addition | Why needed | Simpler alternative rejected because |
| --- | --- | --- |
| A new adopted service (`extract`) | reading scans and PDFs needs OCR and format parsers | doing it in the gateway puts native code and hostile input in the trusted zone; Paperless can't extract without filing (research R3) |
