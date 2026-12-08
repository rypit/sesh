# 0047. Sheets and Slides, through their own MCP servers

- **Status**: Accepted
- **Date**: 2026-12-08
- **Feature**: specs/045-google-sheets; a later spec for `google_slides`
- **Supersedes / Amends**: ADR 0045 (decision 3: two more features; decision 5: two more hosts, one module each)

## Context

`google_docs` reads a spreadsheet or a presentation as text, through
Drive, and edits only a Google Doc. The person asks for more: "I want
to be able to edit sheets too", then "Sheets and slides should also be
supported".

Google hosts an MCP server for each, both generally available. Read
on 2026-12-08, from Google's documentation and each server's own list
of tools (which needs no token):

- **Sheets** (`sheetsmcp.googleapis.com`), 9 tools: `get_values`,
  `get_spreadsheet`, `update_values`, `update_formulas`,
  `append_values`, `batch_clear_values`, `insert_dimension`,
  `copy_sheet_to_another_spreadsheet`, and `update_spreadsheet`, which
  takes the Sheets API's batch-update requests. Scope: `spreadsheets`.
- **Slides** (`slidesmcp.googleapis.com`), 4 tools:
  `read_presentation`, `read_slide_page`,
  `read_slide_page_thumbnail`, and `update_presentation`, which takes
  the Slides API's batch-update requests. Scope: `presentations`.
- Neither server makes a new file or finds one: Drive's does both.
- Both ask the person themselves under the account's policy, in the
  form the other servers use (ADR 0045 d9).

So no new exception is needed: both are reached as ADR 0045 already
says Google is.

## Decision

1. **Two more features, `google_sheets` and `google_slides`**, each
   with its own `client.rs`, the one module holding its server's host
   and scope (the component map gains a row each). Neither is added
   to `google_docs`.
2. **Each has its own grant** (specs/042): the person's one client,
   one more Connect for each. Adding the scopes to `google_docs`
   would end every grant it already has and give a feature that
   reads any file the right to write every spreadsheet and
   presentation.
3. **An agent sees sesh's actions, never a batch-update request.**
   Each action maps to one pinned tool and builds its own arguments;
   where the tool is the batch update, the action builds one typed
   request of a kind the feature's contract lists. Nothing an agent
   writes is passed as a request.
4. **A read asks nobody. Every change asks the person every time,
   with no standing rule**: a spreadsheet or a presentation may be
   shared, and who sees a change isn't known before the call. The
   card shows everything that will be written, and names the file as
   Google does, read as the person.
5. **Finding and creating stay with Drive**, so with `google_docs`,
   which holds Drive's server: its search already narrows to sheets
   and slides and gives the ids these features take. A new
   spreadsheet or presentation is a later change to `google_docs`.
6. **Cells, titles and slide text are outside text**: anyone can
   share a file. They reach an agent as content under the core's
   untrusted header, cut, never as an instruction; each feature has
   its adversarial eval task.
7. **Out of scope for both**: sharing, moving, deleting a file,
   formatting, charts, comments, images and thumbnails (a thumbnail
   is a link on one more host).

## Consequences

- A person connects up to six times for all of Google (once each
  feature), typing their client once.
- The whole tool list grows; its bound (`MAX_TOOL_LIST_BYTES`) is
  raised with each feature, measured (specs/038 FR-007).
- What Google's servers do on a write is only partly documented:
  whether a written `=A1` or a date is parsed, and when Google asks
  the person itself. Each spec lists what a real account must show.
- The constitution's VII already permits a person's documents
  through Google's MCP servers; its words now name spreadsheets and
  presentations (4.0.1, wording).

## Alternatives considered

- **Add both to `google_docs`**: one Connect fewer, but every
  existing grant ends, and one grant would read every file and write
  three kinds. Refused (decision 2).
- **Offer the batch update as it is**: every operation at once, and
  nothing a card could show the person in words. Refused
  (decision 3).
- **The Sheets and Slides REST APIs**: ADR 0045 d1 stands; the MCP
  servers can write.
