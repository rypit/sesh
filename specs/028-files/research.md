# Research: Files in and out

Findings so far, read on 2026-12-01 in Open WebUI v0.13.5's source (the
pinned version). The plan (`/speckit-plan`, after specs/026 is planned)
adds the decisions; an earlier plan built on a gateway-owned store and
a text-extraction service was dropped when the household chose to leave
the bytes in Open WebUI.

## What Open WebUI does with an attached file

- **Upload.** `POST /api/v1/files/`, stored in its data volume under
  `uploads/` as `<file id>_<name>`, with a row in its database (owner,
  content type, size, hash). Nothing expires. Deleting a chat or a user
  doesn't delete their files.
- **Documents** are processed at upload: text is extracted by its local
  loaders and kept on the file's record (`GET
  /api/v1/files/{id}/data/content`); unless
  `BYPASS_EMBEDDING_AND_RETRIEVAL` is set, it is also embedded.
  `RAG_FILE_MAX_SIZE` is enforced at upload.
- **Images** are uploaded unprocessed, and each is sent to the model
  connection as an `image_url` part with a base64 `data:` URL. No
  server setting stops that; the relay must remove them.
- **What reaches the relay about a document:** with sesh's model
  entries (`builtin_tools: false`, no `file_context`), nothing. With
  built-in tools on, an `<attached_files>` block and file tools; with
  `file_context` on, extracted text added to the message. sesh keeps
  both off.
- **The chat's record** (`GET /api/v1/chats/{id}`) lists each message's
  files. The relay already has the chat's id (`X-OpenWebUI-Chat-Id`).
- **A file's bytes:** `GET /api/v1/files/{id}/content`, for its owner
  or an admin. A file's record: `GET /api/v1/files/{id}`.
- **API keys:** the allowed-endpoints restriction is global, by path
  prefix, with no method or wildcard. Reaching file routes with the
  per-person key of specs/022 means adding `/api/v1/files`, which also
  allows that person's upload, list and delete.

## Putting a file on a reply

- A chunk from the model connection with a top-level `event` key is
  passed to Open WebUI's event emitter. `{"event": {"type": "files",
  "data": {"files": [...]}}}` saves the files on the assistant's
  message and shows them at once. (The relay drops such events from a
  runtime today, and adds its own `embeds` event the same way.)
- A file item: `{type: "file", id, url: id, name, size, content_type,
  meta: {content_type}}`. The card previews and downloads through
  `/api/v1/files/{id}/content`, so the file must be one of the person's
  files in Open WebUI. An image item shows inline.
- A caller with the person's key can upload a file as that person
  (`POST /api/v1/files/?process=false`), and can attach files to a
  message of a stored chat (`POST
  /api/v1/chats/{id}/messages/{mid}/event`).

## Managing files

- Settings, Data Controls, Files, "Manage": lists only the person's own
  files (`/api/v1/files/user/search`), with search, download and
  delete. `DELETE /api/v1/files/{id}` removes the bytes and the record.
- The screens show a file's name, size, date and extracted content;
  nothing renders extra metadata. A file's extracted content can be
  replaced by its owner (`POST
  /api/v1/files/{id}/data/content/update`).
- `DELETE /api/v1/files/all` is admin-only.

## Other ways in, not used

- **Storage provider `s3`:** the gateway could be Open WebUI's store.
  It would need signed requests, multi-part uploads, ranged reads,
  delete, list and tagging; the uploader's identity comes in a separate
  tagging call; Open WebUI still keeps local copies. Kept as the route
  to a gateway-owned store later (spec FR-013).
- **External document loader:** Open WebUI sends each processed
  upload's bytes to a URL with the uploader's signed identity and the
  file id, and stores the text returned. Chat images are never
  processed, so it can't be the only route.
- **Event webhooks:** `file.uploaded` with the uploader and file id but
  no bytes; private addresses need `ENABLE_LOCAL_WEB_FETCH`.

## Verified in a running stack (2026-12-01, Open WebUI v0.13.5)

A person's account attached a text file in the real interface (driven
by a headless browser) and sent a message.

1. **The chat's record holds the message and its files before the
   model is called.** `chat_completion` in Open WebUI's backend inserts
   the chat (or the turn) with the user's message and its files, then
   calls the model connection. So when a completion request reaches the
   relay, `GET /api/v1/chats/{id}` already lists the files.
2. **A message's `files`** is a list of `{type: "file", id, url, name,
   size, content_type, status, file: {id, user_id, filename, meta:
   {name, content_type, size, file_hash}, ...}}`. The chat's own
   top-level `files` repeats them.
3. **As the owner**, `GET /api/v1/files/{id}` answers 200, `GET
   /api/v1/files/{id}/content` returns the bytes, and `GET
   /api/v1/files/{id}/data/content` returns `{"content": "<extracted
   text>"}` for a document.
4. **The interface's default model is the plain `agent-main`**, which
   goes to the router and not through the relay. Files attached in
   such a chat are outside this feature; only chats with an agent pass
   the gateway.

Still to check while building, each by a stack test: the person's key
reaches the file routes once the allow-list is widened, and only that
person's files; a `files` event the relay adds is saved and shown as a
card that downloads.

## Verified for slice 2 (2026-12-02, Open WebUI v0.13.5)

- **Upload as the person:** `POST /api/v1/files/?process=<bool>&process_in_background=false`,
  multipart, with the person's key. With `process=false` the file is
  kept as it is; with `process=true` and not in the background, its
  text is extracted before the reply, so the gateway's reader finds it.
- **The `files` event:** Open WebUI's middleware passes an `event` in a
  streamed chunk to its emitter, which for `files` saves the items on
  the reply's message, added to any already there. So the gateway
  sends one event with all the turn's files.
- **Through the real interface's route:** a streamed turn in a stored
  chat (`POST /api/chat/completions` with `parent_id: null`) is worked
  by Open WebUI itself, which answers at once; the reply's message in
  the chat's record then holds the file item (`files_stack`).
- **A handed-over file is then one of the conversation's files:** the
  relay's next turn in that chat lists it in its block, as any file
  attached there.

## The document writers (slice 3, 2026-12-02)

- **Spreadsheet: written here, no new crate.** An `.xlsx` is a ZIP of a
  few XML parts. The writer emits five fixed kinds of part and a cell
  as a number, a boolean or an inline string, so a formula can't be
  written at all. It zips with `flate2` and `crc32fast`, both already
  in the tree. Checked by opening its output with openpyxl (the
  formula-shaped cell has type string) and LibreOffice.
  `rust_xlsxwriter` was the alternative: a good crate, but it brings
  `zip` and a dozen crates into the trusted plane for a job of 200
  lines.
- **PDF: `pdf-writer`** (MIT or Apache-2.0, by the Typst authors; its
  own dependencies were already in the tree). It writes a PDF's
  objects; the layout (wrapping, pages, tables) is here.
- **The font's tables are read here** (`make/font.rs`): the character
  map, the widths and a few measures, from the gateway's own font file.
  `ttf-parser` was tried first and dropped: its author has declared it
  unmaintained (RUSTSEC-2026-0192), and `make check` refuses that.
- **The font is DejaVu Sans**, kept in `crates/sesh-gateway/assets/`
  with its licence (Bitstream Vera's, free to embed and to cut down).
  It covers Latin, Greek and Cyrillic, as decided on 2026-12-02. Other
  scripts are refused in plain words: Chinese, Japanese and Korean need
  a font of 10 MB or more, and Arabic, Hebrew and the Indic scripts
  need their letters shaped and ordered, which this writer doesn't do.
- **The embedded font is cut down here** to the glyphs a document uses
  (`make/font.rs`): the other outlines are emptied and the tables a
  reader doesn't draw from are left out. A sample PDF is 23 kB instead
  of 400 kB. The `subsetter` crate does the same and brings twelve
  crates.
- **Checked with real readers:** `pdftotext` returns the text, Greek
  and Cyrillic included; `pdffonts` shows one embedded, subset font
  with a Unicode map; `pdfinfo` reports no JavaScript and no form; a
  page rendered with `pdftoppm` looks right.

## Other work in flight

Merged before this feature: specs/026 (the model channel, ADR 0033),
specs/027 (search, ADR 0034, schema step 7), specs/029 (inference
setup and context limits, ADR 0035) and specs/030 (a turn fits its
model). This feature takes schema step 8 and ADR 0036.
