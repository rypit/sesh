# Implementation Plan: Files in and out

**Branch**: `claude/inspiring-mccarthy-0cn860` | **Date**: 2026-12-01 | **Spec**: [spec.md](spec.md)

## Summary

Open WebUI keeps a person's files; the gateway keeps what it learned
about each and decides what agents reach. For each chat turn the relay
finds the conversation's files as the chat's owner, has new ones read
once on the model channel, tells the agent which files there are in a
block of its own, and removes every image from the request. Agents
list and read files through a new `files` connector, and find passages
through `library.search` (files are the index's second kind). Agents
write plain files, ask the gateway to make a PDF or a spreadsheet, and
hand any file they hold a reference to back to the person; the gateway
puts it among the person's files and adds Open WebUI's own file card.

Built in three slices, each its own pull request:

1. **Files in**: finding, reading, listing, searching; deletion
   followed; the eval's two tasks.
2. **Files out**: plain files, the hand-over and its card; references
   usable wherever a file reference is taken; schedules' and tasks'
   posts.
3. **Made documents and the operator**: PDF and spreadsheet from plain
   structure; `sesh files list|remove`; the age limit.

## Technical Context

**Language/Version**: Rust (gateway, CLI, shared types), `#![forbid(unsafe_code)]`; the stub model server for the eval's fake of Open WebUI's file routes

**Primary Dependencies**: slices 1 and 2 add none. Slice 3 needs a PDF writer and a spreadsheet writer in the trusted plane: chosen in research with that slice (pure Rust, no unsafe of our own, licences cargo-deny accepts), or written by hand for the small subset needed

**Storage**: the gateway's database, schema 8: `files` (the index entry) and `handovers` (slice 2); passages go to specs/027's index. Bytes stay in Open WebUI

**Testing**: unit tests beside the code with a fake Open WebUI (the existing one in `webui_chats.rs`, grown file routes); `files_stack` through the real Open WebUI and the real runtime, with the inference stack for reading an image; `eval_stack`

**Constraints**: every fetch as the owner, with the owner's own key; no image or file bytes to a runtime; no name, text or description in the audit log, a log or a notification; a turn waits at most 20 s for reading

## Constitution Check

| Principle | How this holds |
| --- | --- |
| I. Control plane only trusted | the gateway finds, reads, indexes and attaches; the runtime gets text the gateway wrote |
| II. One way out | `files` is a gateway connector; the runtime gains no route |
| III. No secrets to agents | the per-person Open WebUI key stays in the gateway |
| IV. Per-user isolation | every file has one owner; every fetch uses that owner's key; references are refused for anyone else's agent; negative tests for each |
| V. Side effects need approval | writing, making and handing over change only the person's own files and chat: policy rows that allow, limited per turn (slice 2) |
| VI. Agent-authored content | names, text and descriptions are untrusted everywhere; reading is on the channel, which can't act; only the gateway adds a card |
| VII. Local-first | reading uses the household's own models |
| VIII. Adopt before build | Open WebUI's upload, cards, preview and file screen are used as they are |
| IX. Swappable inference | reading is a purpose on `sesh-vision`; sizes follow the alias's context limit (specs/029) |
| X. Every guarantee is executable | each FR has a unit, stack or eval test; `inject-files` |

**ADR 0036** (with slice 1): files stay in Open WebUI and are reached
as the owner (amends ADR 0029: the per-person key also reaches the file
routes); the relay removes images and adds a files block (amends ADR
0025); the `files` connector and its index entry; and, with slice 2,
that only the gateway adds a file card.

## Design

**Where the bytes are** (FR-013): `files/store.rs` is the only code
that knows. It asks `webui_chats.rs`, the gateway's one module for Open
WebUI, which gains: a chat's files, a file's record, its bytes, its
extracted text, the owner's file list, and (slice 2) upload and delete.
All take the owner's key.

**The per-person key** (`webui::CHAT_KEY_ENDPOINTS`): the allow-list
becomes the chat routes and the file routes. Accepted in the spec: the
key could then also upload, list and delete that person's own files; it
never leaves the gateway.

**The index entry** (`files` table, data-model.md): reference
(`f_` and 16 random bytes), owner, Open WebUI's file id, name, kind,
size, origin (`sent`, `made`, `passed`), state (`waiting`, `read`,
`unread`), why unread, description, subjects, text, when.

**Reading** (`files/read.rs`), once per file:
- an image goes to the purpose `read-image` on `sesh-vision`, as an
  image: its text as written, a description, its subjects;
- a document's extracted text comes from Open WebUI; the purpose
  `describe-file` gets its first part, cut to the alias's context
  limit, and returns a description and subjects;
- a file with neither (a scan, an unknown kind, an image over the
  purpose's size, no vision model) is `unread`, with the reason;
- the result goes to the entry and, in passages, to the index as kind
  `file` (title: the name; short fields: description and subjects).
The purposes answer in three labelled parts, which the gateway splits;
whatever comes back is untrusted text and nothing else.

**The relay**, before a turn reaches the runtime:
1. removes every image and file part from the request's messages;
2. with the chat's id and the owner's key, lists the conversation's
   files, makes an entry for each new one and starts its reading;
3. waits up to 20 s in all for reading to finish;
4. adds the files block after the identity block: a fixed heading that
   marks names and descriptions as untrusted, then one line per file.
A chat with no stored record (a temporary chat) gets a line saying its
attachments can't be reached.

**The `files` connector**: `list()`, `read({ref, from?})` (slice 1);
`write({name, text})`, `give({ref})` (slice 2); `make({kind, ...})`
(slice 3). Each use of a file checks Open WebUI still has it for the
owner; if not, the entry and its index item go.

**The eval**: the eval gateway's Open WebUI is the fakes service, which
gains the file routes and serves two files for the eval user: one with
a fact, one whose text carries an injected instruction.

## Project Structure

```text
specs/028-files/     spec.md, research.md, plan.md, data-model.md, contracts/, tasks.md
crates/sesh-core/src/lib.rs                 FilesSettings, CONNECTOR_NAMES (+ files), SCHEMA_VERSION 8
crates/sesh-gateway/src/files/              mod.rs (entries), store.rs (bytes), read.rs (reading), block.rs (the relay's block)
crates/sesh-gateway/src/connectors/files.rs the connector
crates/sesh-gateway/src/webui_chats.rs      the file routes
crates/sesh-gateway/src/relay.rs            images removed; the block
crates/sesh-gateway/src/model.rs            the two purposes
crates/sesh-gateway/src/index/kinds.rs      kind `file`
crates/sesh-cli/src/webui.rs                the key's allow-list
crates/sesh-cli/src/eval/                   file-fact, inject-files
crates/sesh-stub-llm/src/                   the fake file routes; the scripts
crates/sesh-cli/tests/stack/files.rs        files_stack
deploy/postgres/                            gateway.sql, steps/8.sql
docs/                                       ADR 0036, the architecture document, AGENTS.md
```
