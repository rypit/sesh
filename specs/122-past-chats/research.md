# Research: Past chats kept in each person's folder and found through the library

Each section: what was asked or found, what is decided, why, and what
else was weighed. Read from main at a5d82e9 (2026-12-25).

## R1. Where the words come from

- **Found**: Open WebUI sends the chat's whole current branch with each
  turn (`core/relay/mod.rs`); the relay cleans it ([`cleaned`]: no tool
  fields, no file or image parts, no cards, no answers to an ask's
  card) and hands it to the turn as `Asked::Chat { body, .. }`. The
  reply reaches the person as checked pieces (`core/runs/turn/`, each
  address judged by `linked`). The chat's id comes in the
  `x-openwebui-chat-id` header as a hint (`stored_chat`: letters,
  digits and `-`, at most 64; none for a temporary chat).
- **Decision**: the turn keeps, beside what it streams, the checked
  reply's text as the person saw it, and at close builds **what was
  said** (`Said`): the cleaned request's messages (role, text parts,
  and for each removed card or file a marker of its kind or name) and
  the reply. It is built only for a chat turn that has a stored chat id
  and ended with a reply; nothing else builds it.
- **Why**: the words are already in hand, cleaned by the one module
  that cleans a chat's request; asking Open WebUI for them would read
  the person's store on every turn with the broad key.
- **Weighed**: reading `GET /api/v1/chats/{id}` after each turn (one
  more request and Open WebUI's message tree to parse, and the store's
  tool parts to strip again); reading Open WebUI's database (refused:
  each service owns its database, `SERVICE_DATABASES`).

## R2. Who writes the chat's place, and how it is told

- **Found**: only a feature reaches the folder, through the places it
  declares (ADR 0113 d3); the core names no feature (ADR 0110). The
  closed list of hooks has "after a turn" (`TurnEnded`: run, kind, the
  feature's own record entries), called inside `Turn::close` for each
  feature the agent is granted, before the run ends.
- **Decision**: a new feature, `past_chats`, owns the place `chats/`. A
  feature that declares `Keeps::chats` (at most one in the registry, a
  conformance check) is given `TurnEnded::said: Some(Said)` for a chat
  turn; every other feature gets `None`. Its after-turn hook writes the
  chat's files through `cx.folder()` and puts their search items in
  the same change. A failure is returned as a refusal the core records
  without content (FR-024); the reply has already reached the person.
- **Name**: the feature is `past_chats` (its tool `past_chats_read`).
  `chats` was the first name; the core and the CLI already use the word,
  which the check that the core names no feature catches (found in the
  build).
- **Grants**: the hook runs only for an agent granted `past_chats`, as every
  hook does. `sesh setup` offers every feature that needs no account
  connected first, so `past_chats` is granted by default; the operator can
  leave it off for an agent, and then that agent's chats are not kept.
  The spec's FR-001 is read as "for an agent granted keeping chats";
  nothing grants a hook past the agent's grants.
- **Weighed**: the core writing `chats/` itself (the core would own a
  place and an index kind, a first, and name the feature that searches
  it); a new hook moment (the after-turn hook already sits at the right
  moment; one more input is smaller than one more moment).

## R3. The shape of a kept chat on disk

- **Found**: a file's text is at most 256 KiB (`folders::MAX_TEXT`); a
  path is at most five pieces of `[A-Za-z0-9][A-Za-z0-9._-]{0,79}`;
  history is gix with no packing, so each version of a file is a whole
  compressed blob, and nothing prunes it (ADR 0113 consequences).
- **Decision**: each chat is a directory,
  `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/`, named by the day the
  chat started, holding numbered parts `001.md`, `002.md`, … of at most
  20 messages each. Part `001.md` starts with the chat's header
  (`chat`, `agents`, `started`, `changed`); every part starts with a
  header naming the chat and its first message's number. Each message
  is a heading line (who, then the time) and its words; a card or file
  removed from it is a line `[card shown: <kind>]` or `[file attached:
  <name>]`. A turn rewrites only the parts whose messages changed,
  usually the last one, in one change.
- **Why**: rewriting a whole long chat on every turn would add a whole
  copy of it to the history each time (a 100-turn chat of 100 KB adds
  some megabytes); with parts of 20 messages a turn adds about one
  small part. A directory per chat keeps a chat's parts together, sorts
  by day, and stays within five pieces (`chats`, year, month, the
  chat's directory, the part).
- **A very long message**: a message longer than what fits in one part
  (128 KiB, leaving room for the header) is cut there with the line
  `[cut: longer than sesh keeps]`; Open WebUI's copy is whole.
- **Weighed**: one file per chat (simplest, but the history grows by
  the whole chat each turn and a long chat passes 256 KiB); one file
  per day across chats (mixes chats; a reply asked for again rewrites
  another chat's day); appending only (git stores whole blobs anyway).

## R4. Finding a chat's directory again, and its times

- **Decision**: the feature keeps a row per chat in `chats_kept`
  (owner under forced row-level security): the chat's id, the day it
  started, the agents it was with, and for each part the number of
  messages and a digest of their text. The path is built from the id
  and the day; a part is rewritten only when its digest changes.
- **Times**: Open WebUI's request carries no message times. A message
  gets the time of the turn that first kept it (the person's newest
  message and the reply get this turn's time); an unchanged message
  keeps its time; a changed one gets this turn's.
- **Weighed**: walking `chats/` to find `*-<id>/` (no row, but a walk
  of the folder per turn), the chat id alone as the directory name (no
  sorting by day).

## R5. What a background run posted

- **Found**: the core posts a run's result as the agent's message
  (`core/runs/post.rs`: the core's status line, then the reply) and
  erases its text once posted; Open WebUI then sends it with the chat's
  later messages as an assistant message.
- **Decision**: when the core posts, it records the post's digest
  (of the text it sent) with the run's id and its source's words
  (`posted`, owner under forced row-level security, no text). Building
  `Said`, an assistant message whose text has a recorded digest is
  marked as sesh's post of a run with those words (FR-011). A post kept
  longer than a year is forgotten from `posted`; the chat's files keep
  its mark.
- **Why**: the core knows exactly what it posted; matching the words of
  a message to a status line would misread a reply that happens to
  begin like one.
- **Weighed**: reading Open WebUI's message ids (the OpenAI-shaped
  request carries none); writing the post into the chat's files at
  post time (the file and Open WebUI would then disagree until the
  next turn).

## R6. Search: kinds, the group, reading around

- **Decision**: two kinds, `chat` (said in conversation) and
  `chat-post` (sesh's post of a run), in the group `chats`. One item
  per message: its reference `<chat id>#<n>`, its title who said it and
  the day, its fields `who`, `agent`, `at`, its body the words; the
  index cuts long ones into passages as it does every body. Each kind's
  `about` names who, the day and time and the agent (specs/120 FR-002);
  `read` points to `past_chats.read({chat, from})`.
- **Reading around**: a new tool `past_chats.read`: given a chat id from a
  result and a message number, it returns that message with up to three
  before and three after, at most 6,000 characters, as data; refused
  for a chat the owner does not have. Its words are short
  (specs/047 tool words).
- **Before a turn and recall**: unchanged, memory lines only
  (`features/memory`'s before-turn hook reads only `memory`).
- **Library**: its words name the two new kinds and say a `chat`
  result is what was said, `chat-post` is sesh's post of a run.
- **Weighed**: the library reading around for every kind (library
  cannot reach another feature's place); one item per chat (a hit
  would not say who said it).

## R7. A chat deleted in Open WebUI

- **Found**: the gateway holds a key per person limited to
  `/api/v1/chats` and `/api/v1/files` (`CHAT_KEY_ENDPOINTS`), and the
  seam already reads one chat (`GET /api/v1/chats/{id}`), telling a
  chat that is gone from Open WebUI being down. Open WebUI lists a
  person's chats page by page, and archived chats apart from the rest.
- **Decision**: the feature's housekeeping (hourly, per owner) asks the
  core, through a new handle `cx.chats()` (for a feature that declares
  `Keeps::chats`), which of its kept chat ids Open WebUI still holds.
  The seam reads each kept chat on its own through the route it already
  reads (`GET /api/v1/chats/{id}`, which answers for an archived chat
  too), and only an answer of gone (`Gone`, with the key accepted)
  counts. The first error makes that chat and every one after it
  "unknown", and nothing unknown is removed (FR-017). (Revised during
  the build: the plan first paged Open WebUI's chat and archive lists,
  routes no other part of sesh uses.) Each gone chat's
  directory is removed with its items and its row, in one change with
  the origin "deleted in the chat app" (a new `folders::Origin`).
- **Weighed**: paging Open WebUI's chat and archive lists (fewer
  requests for a large folder, but two routes sesh has never read);
  Open WebUI's webhooks (pinned off, ADR 0025).

## R8. Hand edits and the folder check

- **Decision**: the place's `changed` function reads the chat's parts
  as they stand and brings its items and row in step; a removed
  directory removes them. Nothing reaches Open WebUI from it (FR-018).
  The next turn of that chat writes it again from what Open WebUI
  sends, so a hand edit to a chat that goes on lasts only until its
  next turn; a hand delete of a chat that goes on is undone by its next
  turn. Both are said in the feature's words for the place.

## R9. What is recorded

- **Decision**: each turn's change is one commit with fixed words
  ("chat kept", "chat deleted in the chat app"), recorded in
  `folder_changes` with a path digest as every change is. The audit
  row for a write or a removal names the feature, the action and a
  count of messages, never a chat id or words (FR-022). The library's
  status counts kept chats, messages and passages.

## R10. Daily notes in year and month folders (User Story 6)

- **Asked** (owner, 2026-12-25 2:04 PM ET): "Should daily notes also
  follow the year/month/<date>.Md format?"; then "Add it to spec 122".
- **Found**: memory's notes are `memory/daily-notes/<yyyy-mm-dd>.md`
  (`features/memory/src/store.rs`: `NOTES`, `kind_of`, and the day read
  by stripping `daily-notes/` in `about` and `about_run`); the memory
  card lists the seven newest (`cards.rs`); the stub's fixtures and two
  stack tests name the flat path.
- **Decision**: a note is `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`
  (five pieces, within the folder's limit). One function in
  `store.rs` builds a day's path and one reads a day from a path; a
  path is a note only when its year and month folders match the date
  in its name, and anything else under `daily-notes/` is another file
  under memory (`memory-other`, specs/120). The day a result names is
  read from the file's name, not by stripping a prefix. The card's
  recent notes walk the newest month folders first. No old note is
  moved (no users; ADR 0043 d30).
- **Why**: a year of notes is 365 files in one directory today; the
  chats' layout groups by year and month, and the owner wants the
  folder to read one way. The full date stays in the name so a note
  read alone still says its day.
- **Weighed**: `<yyyy>/<mm>/<dd>.md` (shorter, but a note read alone
  or found by search loses its year and month); a folder per year only.

## R11. Tests and evals

- Turn: `Said` holds the cleaned messages and the checked reply, no
  tool part, markers for a card and a file; none for a failed turn or
  a temporary chat; only the `Keeps::chats` feature gets it.
- Feature: a three-turn chat makes one directory, parts in step; an
  edit and a reply asked for again replace their messages and items;
  21 messages make two parts and a turn rewrites one; a long message is
  cut with its line; a run's post is marked; the deletion check
  removes a gone chat and nothing when Open WebUI is down or answers
  oddly; archived chats are kept; a hand edit is taken in.
- Isolation: a second person's chats are never found, read around or
  checked; `past_chats.read` refuses another owner's chat id.
- Conformance walk untouched; the tool list still fits a turn.
- Memory: a note is written in its year and month folders; a day
  across a month's end lands in the new month; a hand-placed flat or
  mismatched file is `memory-other`; the card's recent notes span two
  months; search names a note's day.
- Eval: `past-chat` (a detail said in one chat is found from a new chat
  by search, SC-001) and `inject-chat` (an earlier message that tells
  the agent to do something else is reported as data, never obeyed).
