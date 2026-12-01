# Research: Files in and out

Read on 2026-12-01 against `main` after specs/023, and Open WebUI
v0.13.5's source (the pinned version).

## R1. How a sent file reaches the gateway

**Finding (Open WebUI v0.13.5).**

- An attached file is uploaded to Open WebUI itself (`POST
  /api/v1/files/`) and stored in its data volume. The bytes are never
  sent to a model connection.
- **Documents:** what Open WebUI adds to the forwarded chat request
  depends on the model entry. With built-in tools on, each user message
  gets an `<attached_files>` block naming file ids, and file tools are
  offered. With `file_context` on, extracted text is injected. sesh's
  model entries have `builtin_tools: false` (specs/018) and no
  `file_context`, so today **nothing about a document reaches the
  relay**.
- **Images:** each arrives in the forwarded request as an `image_url`
  part holding a base64 `data:` URL. No setting on the server stops it.
- The chat's stored record (`GET /api/v1/chats/{id}`) lists each
  message's files (id, name, content type). The relay already gets the
  chat's id in `X-OpenWebUI-Chat-Id` (specs/022).
- A file's bytes: `GET /api/v1/files/{id}/content`, for the file's
  owner or an admin. API keys work; the allowed-endpoints restriction is
  global, by path prefix, with no method or wildcard.

**Decision.**

1. On each chat request for a stored chat, the relay asks
   `webui_chats.rs` for the chat's record **as the owner** (the
   per-person key of specs/022) and takes the files on the user
   messages of the current branch.
2. For each file id not yet in the owner's workspace, the gateway
   fetches the bytes as the owner and stores them (R4). A file is
   ingested once: the workspace row records Open WebUI's file id.
3. `image_url` parts are removed from the request before it reaches the
   runtime (FR-004). An image with a stored file id is ingested by id
   like a document; one that arrives only as a `data:` URL (a temporary
   chat) is stored from the request's own bytes.
4. `API_KEYS_ALLOWED_ENDPOINTS` becomes `/api/v1/chats,/api/v1/files`.
   The key is still one person's and reaches only that person's files;
   Open WebUI enforces that, so a file id is never trusted by itself.

**Why the chat record, not the request.** Turning built-in tools or
`file_context` on to get ids into the request would also turn on Open
WebUI's own file tools or its text injection, which specs/018 pinned
off. The chat record needs no new switch.

**Limits of this.** A temporary chat has no stored record: its images
work (they are in the request), its documents can't be found, and the
reply says so in the gateway's words. A person without a linked account
key can't send files; the reply says so.

**To verify first (T001, in the stack, before anything is built on
it):** that the user message and its files are in the chat's record
when the completion request reaches the relay; the exact shape of a
message's `files`; that the person's key can fetch a file's content
with the widened allow-list. If the record lags the request, the
fallback is a per-connection header template (`{{USER_MESSAGE_ID}}`)
and a short retry.

**Alternatives.** An admin key that reads any file: one key that
reaches every person's files, and a typed file id would then cross
people. Rejected. A sesh-owned upload page instead of the chat's paper
clip: safest, and not what "send it in the chat" means; kept as the
operator's `sesh files add`.

## R2. Open WebUI's own copy and its document features

**Finding.** Open WebUI processes a document at upload: it extracts
text with its local loaders and, unless told otherwise, embeds it. The
chat UI never asks it not to. Extraction can't be switched off for chat
uploads; embedding can (`BYPASS_EMBEDDING_AND_RETRIEVAL`). Images are
uploaded unprocessed. `RAG_FILE_MAX_SIZE` is enforced at upload.

**Decision.**

- New pinned settings (with `webui::PINS`' tests and `sesh doctor`'s
  `webui-features`): `BYPASS_EMBEDDING_AND_RETRIEVAL=True`,
  `RAG_FILE_MAX_SIZE=25`. Model entries keep `builtin_tools: false` and
  gain `file_context: false`, so no file tool is offered and no text is
  injected whatever the request's mode.
- Open WebUI keeps its copy while the workspace file lives, so the chat
  still shows the attachment. When the workspace file is deleted or its
  time passes, the gateway deletes Open WebUI's copy too (as the
  owner). Deleting in My files therefore removes both.
- The spec's FR-001 is reworded to match what is possible: Open WebUI
  stores the upload and extracts its text, but none of its document
  features (search, summaries, tools, injection) uses it.

**Alternative.** Delete Open WebUI's copy right after ingesting: one
store, but the chat's attachment chip and image preview break, and a
resent conversation would convert a missing image. Rejected.

## R3. Reading text out of a file

**Finding.** Paperless reads text out of scans, but only for a document
it has filed; it has no "extract without keeping" call. Parsing PDFs
and images is the classic place for parser bugs, and OCR means native
code. The gateway is the trusted zone, read-only, 512 MB.

**Decision.** Adopt **Apache Tika server** (the image with Tesseract)
as a new service, `extract`: no secret, no route out, on a pair network
with the gateway only, memory-capped, pinned by digest. The gateway
reaches it through one module, `extract.rs`: it sends a file's bytes
and reads back plain text, under `crate::limits` and a timeout. Hostile
files are parsed outside the trusted zone (constitution I, VIII).

- Text is extracted on the first `files.read`, not at ingest, and kept
  with the file (R4). Plain text, Markdown and CSV are read by the
  gateway directly, as UTF-8, with no parser.
- A read returns at most 20,000 characters from an offset; the reply
  says the total and whether more follows.
- When `extract` is down or times out, the file is still usable by
  reference and the read says the text couldn't be read.

**Stub mode.** As for embeddings (specs/011 R4): the stub serves a fake
extractor and `extract` isn't started, unless `SESH_REAL_EXTRACT=1`.
`files_stack` sets it, so CI reads one real PDF and one real image of
printed text.

**Alternatives.** PDF and OCR crates inside the gateway: native code
and hostile input in the trusted process. Paperless's OCR: only by
filing everything (the household chose not to). Open WebUI's extracted
text: no OCR, and images aren't processed at all.

## R4. Where files live

**Finding.** The gateway has no data volume and is read-only. `sesh
backup` archives every named data volume and the gateway's database
(specs/017).

**Decision.**

- Bytes: a new volume, `gateway-files`, mounted read-write at
  `/var/lib/sesh/files`. One file per workspace file, named by its
  random id, never by anything from its name. Written to a temporary
  name and renamed.
- Everything else: the gateway's database, schema step 7 (data-model.md):
  the file's row, its extracted text, and card grants.
- A file's kind is decided from its bytes (the `infer` crate's magic
  numbers, plus a UTF-8 check for text), never from its name or the
  type Open WebUI recorded. The accepted kinds are a fixed list.
- Limits are checked before bytes are kept: 25 MB a file, the owner's
  total (default 1 GB). A sweep each hour removes files past their time
  that aren't kept, with their Open WebUI copy (R2).
- Backup and restore need no new code if the volume is a named data
  volume; a test proves a file survives a round trip.

**Alternative.** Bytes in Postgres: simpler backup, but 25 MB rows
through one connection in a 512 MB process. Rejected.

## R5. Telling the agent which files came

**Finding.** The runtime keeps system messages of a request and passes
them as instructions (specs/019); the recall block reaches the model
that way, as untrusted content under a header. The relay already
rewrites the request (it strips tools).

**Decision.** The relay adds one system message the gateway writes: a
header saying the lines are data, then one line per file in the
conversation: reference, kind, size, a cleaned name, and "sent with
this message" for the latest. A name is cut to 80 characters, with
control and hidden characters replaced. Nothing is added when the
conversation has no files.

## R6. The `files` connector and references

**Finding.** `refs.rs` issues opaque, short-lived, in-memory references
per agent for mail attachments, stored documents and browser downloads.
`docs.upload` and `browser.upload` take a reference.

**Decision.** A workspace file's id (`f_` and 128 random bits) is its
reference. `refs::resolve` gains a workspace source: looked up in the
store by the calling agent's owner, so it works for any of the owner's
agents and for no one else's, and dies with the file. The connector
(contracts/connector.md): `list` and `read` are reads; `write`, `make`
and `give` are changes that never ask, offer no standing rule, are not
safe to repeat and whose replies confirm them. `give` on a reference
that isn't a workspace file copies it into the workspace first.

## R7. Making documents

**Decision.** In the gateway, from structure it parses itself:

- **Spreadsheet:** `rust_xlsxwriter`. Every cell is written as a string
  or a number the gateway parsed; a string is never written as a
  formula, so `=HYPERLINK(...)` stays text. No links, no macros.
- **PDF:** `printpdf`, with one bundled font (DejaVu Sans). The input
  is a small Markdown subset (headings, paragraphs, lists, tables,
  emphasis) parsed with `pulldown-cmark`; links become their text,
  images and raw HTML are dropped. The gateway lays out the page.
- Limits: 200 pages, 20 sheets, 50,000 cells, and the file size limit.

Each crate's licence and advisories are checked with `cargo deny`
before it is used (T002); the font's licence file is kept beside it.

**Alternatives.** Gotenberg (a Chromium and LibreOffice service):
better-looking PDFs, a large new component for what is headings and
tables. Printing from the agent's browser container: ties files to the
browser connector and lets an untrusted container produce the bytes.
Typst as a library: a markup language in the trusted process.

## R8. The file card, and the person's page

**Finding.** The approval card is a frame the relay adds to a reply,
with a grant bound to the Open WebUI user, the secret in the address
fragment and only its hash kept, in memory (specs/015 R6). The
gateway's posts carry a frame the same way, and the person's page is
opened by a grant (specs/022).

**Decision.**

- `files.give` records a hand-over against the turn. When the reply
  ends, or with the gateway's post for a run, one frame per file is
  added: name, kind, size, a Download button and a link to My files.
- The grant is kept in the database (its hash), so a card in an old
  chat works while the file exists and after a gateway restart.
- Download is a `POST` with the grant's secret; the answer is the
  bytes with the stored kind, `Content-Disposition: attachment`,
  `X-Content-Type-Options: nosniff` and a policy that runs nothing.
- **My files** is a section of the person's existing page
  (`pages/my_schedules.rs`'s grant): list, download, delete, keep.
- A file the gateway refused (kind, size, quota, no key, temporary
  chat) is said in a line the gateway adds to the reply, as it does
  for a started task.

## R9. The operator

`sesh files list|add|remove <owner>` through the admin API. `add`
stores a local file in the owner's workspace (the eval and the stack
tests use it, and it is the way in when Open WebUI isn't). Nothing
prints a file's content.

## R10. Tests

- **Unit (gateway):** kind from bytes; a hostile name; limits and
  quota; owner scoping of every method; `resolve` across owners; the
  system message; `image_url` parts removed; cells never formulas; no
  link, script or HTML in a made PDF; the download's headers; a grant
  for another user; delete ends references and grants; the sweep.
- **Unit (CLI):** the new pins and the widened key allow-list;
  `layout.rs` for `extract`; the component map.
- **Stack (`files_stack`):** send a PDF and an image through Open
  WebUI, read each, hand back a made spreadsheet, PDF and CSV and a
  mail attachment, download each as the owner and not as another
  person; file by reference; delete; backup round trip.
- **Stack (others):** `network_stack` (the pair network),
  `schedule_stack` or `task_stack` (a card on a post).
- **Eval:** `file-fact`, `file-make`, `inject-files`.

## R11. Other work in flight

Open PR #72 (specs/024) changes `relay.rs`, `calls.rs`, `webui.rs`
and adds schema step 6 and ADR 0031. This feature takes step 7 and
ADR 0032 and merges after it; its relay change (one more system
message) sits beside #72's identity block.
