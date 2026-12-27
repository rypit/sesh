# 0036. A person's files stay in Open WebUI; the gateway reads them as their owner and tells agents what is in them

- **Status**: Accepted; amended by 0117
- **Date**: 2026-12-02
- **Feature**: specs/028-files (slice 1: files in)
- **Supersedes / Amends**: ADR 0029 (the per-person Open WebUI key also reaches that person's file routes); ADR 0025 (the relay removes images from a request and adds a block about the conversation's files); ADR 0034 (files are the index's second kind)
- **Amended by**: ADR 0043 (decisions 6, 8, 11, 18: the files block comes from a before-a-turn hook and a hand-over is an informing effect, not relay code that names files; file references are the core's, which asks the issuing feature for the bytes; reading a file is deferred work); ADR 0102 (a file's bytes are kept in sesh's own store and read by the converter; Open WebUI is never asked for a file's text)

## Context

A file attached to a chat never reached an agent. Open WebUI tells a
model connection nothing about an attached document, and sends an image
as bytes inside the request; the runtime keeps only a message's text.
Open WebUI already does the visible half well: the paper clip, a card
for each file, a preview, and a screen where each person sees and
deletes their own files.

The household chose to leave the bytes in Open WebUI and to use its
interface as it is, with the gateway behind it.

## Decision

1. **Open WebUI keeps the bytes.** The gateway keeps an entry per file:
   whose it is, Open WebUI's id for it, and what was read from it.
   Where the bytes are is known to one part of the gateway
   (`files/store.rs`), which asks the gateway's one Open WebUI module
   (`webui_chats.rs`).
2. **Every fetch is as the owner.** The gateway uses the key Open WebUI
   issued for that person (ADR 0029), now allowed on the chat routes
   and the file routes. Open WebUI itself refuses that key anything of
   another person's. The key never leaves the gateway; with it the
   gateway could also upload, list and delete that person's own files.
3. **The relay finds a conversation's files itself**, from the chat's
   record, with the chat id Open WebUI sends and the owner's key. It
   never takes a file from text in a message.
4. **A file is read once, on the model channel** (ADR 0033), by a
   purpose of this feature:
   - an image is handed to `read-image` as an image, which returns its
     text, a description and its subjects;
   - a document's text is what Open WebUI extracted, and
     `describe-file` returns a description and subjects from its start;
   - anything else is kept as a file that can't be read, with the
     gateway's reason.
   The calls can't act. What they return is stored as untrusted text,
   in the entry and, in passages, in the index as kind `file`.
5. **No file's bytes reach a runtime.** The relay removes every image,
   file and other non-text part from a request, for every agent. What
   the files are, the gateway says in a block of its own after the
   identity block: a fixed heading, then a line per file with its
   reference, cleaned name, kind, size and description.
6. **A turn waits at most 20 seconds for reading.** A file not read by
   then is listed as such, and `files.read` waits for it again.
7. **Agents use a `files` connector**: `list` and `read`, both reads
   with no policy row. A reference (`f_` and 32 hex digits) works only
   for its owner's agents; another person's is as unknown as one that
   never existed. Finding a passage is `library.search` (ADR 0034).
8. **Deleting a file in Open WebUI removes it for agents.** Each use of
   a reference asks Open WebUI whether the owner still has the file; if
   not, the entry and its index item go.
9. **Open WebUI's own document features stay off** for sesh's agents:
   no file search, file tools, or file text added to the conversation.
10. **An agent makes a file only through the gateway** (slice 2).
    `files.write` takes a name and text and uploads a plain file
    (`.txt`, `.md`, `.csv`) into the owner's files, as the owner. The
    agent never names where it goes.
11. **Only the gateway attaches a file to a reply.** `files.give`
    records a hand-over; when the turn's reply ends, the relay adds
    Open WebUI's `files` event built from those records alone. A
    `files` event from a runtime is dropped like every other event
    (ADR 0025). A scheduled run's or a task's hand-overs are read from
    its recorded steps and ride on the gateway's post.
12. **Writing and handing over ask nobody.** They change only the
    person's own files and their own chat, so their one policy row
    allows them, with no standing rule. They are limited per turn, and
    audited before they run with no name or text.
13. **A file's reference is taken wherever a reference is.** A file
    can be filed with `docs.upload` or uploaded with `browser.upload`,
    under those methods' own approval behaviour; a reference from
    another connector can be handed over, which first copies it into
    the person's files.
14. **The gateway makes PDFs and spreadsheets itself** (slice 3).
    `files.make` takes plain structure (a title, headings, paragraphs,
    lists, tables; sheets of rows) and the gateway writes the file. An
    agent never supplies a document's bytes. Neither writer can write
    anything active: the PDF writer puts only text and ruled lines on a
    page, and the spreadsheet writer stores text as text, so nothing an
    agent sends becomes a formula, a link, a script or a macro.
15. **A made PDF holds Latin, Greek and Cyrillic text**, in one font
    (DejaVu Sans) embedded in the gateway. Content in another script is
    refused, saying so; spreadsheets and plain files take any script.
16. **The operator lists and removes a person's files without seeing
    their names** (`sesh files list|remove`), and may set an age after
    which the gateway removes files (`[gateway.files] max_age_days`,
    default never). Removal is from Open WebUI, as the owner, then the
    gateway's entry and index item.

## Consequences

- People attach, preview and delete files where they already do.
- Files are tied to Open WebUI until sesh has a store of its own. An
  Open WebUI admin can read anyone's files there.
- The per-person key is wider than before: chat and file routes.
- A chat that isn't stored (a temporary chat) can't have its files
  found; the agent is told so in the gateway's words.
- Each turn of an agent with `files` makes one more request to Open
  WebUI, for the chat's record.
- A scanned PDF with no text in it is listed but not read; reading
  scans page by page is a later step.
- A plain chat with a model, without an agent, doesn't pass the
  gateway: files attached there are outside this.
- An agent can fill a person's files: up to ten a turn, each at most
  1 MiB written, within the per-person bound. The person deletes them
  in Open WebUI.
- Two turns of one agent at once share one record of hand-overs: a
  file handed over in one may appear under the other's reply. Both are
  the same person's chats.
- One crate joins the trusted plane, `pdf-writer`, and a 760 kB font
  file joins the gateway's binary. The gateway reads that font's
  tables with code of its own.
- The age limit counts from when the gateway first saw a file, and it
  removes files the person sent as well as ones agents made.
- A reply that isn't streamed can't carry a card; the gateway names
  the file in a line of its own and the file is among the person's
  files.

## Alternatives considered

- **A file store of sesh's own** (the first plan): control of the
  bytes and no dependence on Open WebUI, at the cost of rebuilding
  upload, cards, preview and the file screen. Kept possible by decision
  1.
- **The gateway as Open WebUI's storage provider (S3)**: signed
  requests, multi-part uploads and ranged reads to implement, and Open
  WebUI still keeps local copies.
- **Open WebUI's external document loader**: gets documents at upload,
  but never chat images.
- **Sending images on to the agent's model**: file bytes in an agent's
  conversation, on a model that can act.
- **Open WebUI's own file search and file tools**: tools the gateway
  doesn't see or audit, and text added to the conversation as if the
  person wrote it.
