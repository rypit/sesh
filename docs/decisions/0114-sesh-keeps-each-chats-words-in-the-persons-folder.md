# 0114. sesh keeps each chat's words in the person's folder

- **Status**: Proposed; amended by 0117
- **Date**: 2026-12-25
- **Feature**: specs/122-past-chats
- **Supersedes / Amends**: amends ADR 0113 (decision 10: a day's note
  is `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md`, not straight
  under `daily-notes/`; a new place, `chats/`, beside memory, schedules
  and skills); builds on ADR 0029 (the gateway's key for each person's
  chats, which it already holds) and ADR 0109 (the one turn, which now
  says what was said)

## Context

Open WebUI keeps every chat and sends the chat's whole current branch
with each turn, so an agent sees the chat it is in and nothing of an
earlier one. sesh kept no conversation: a background run's result was
erased once posted, and the router keeps no record (ADR 0061). What the
agent remembered was what it chose to save during a chat. The owner,
2026-12-24, while folder memory was specced: "effectively sesh will
need access to chat history for this to be effective". On 2026-12-25
he chose a copy of each chat in the person's folder, holding only what
was said, found through the library under a chat label, with nothing
added before a turn, and a chat deleted in Open WebUI removed at sesh's
next check. He then asked for each day's note to sit in year and month
folders like the chats.

## Decision

1. **The turn says what was said.** When a chat's turn in a stored chat
   ends with a reply, the turn builds `Said`: the messages of the
   request the relay cleaned (the person's and the agent's, text parts
   only, no system, tool or tool-call-only message), a mark for each
   card or file the relay took out (a card's feature, a file's name,
   never an address or bytes), and the reply as the person saw it after
   the link check. It is built from what the turn holds; the chat app
   is not asked. A temporary chat, a failed turn and a background run
   say nothing.
2. **One feature keeps past chats.** A feature that declares
   `Keeps::chats` (at most one in a registry, a conformance check) is
   told `Said` in its after-a-turn hook; every other feature is told
   nothing of it. The hook runs only for an agent granted that feature,
   as every hook does; `sesh setup` grants it by default.
3. **A chat is a directory of small parts.** The feature `past_chats` owns
   the place `chats/`. A chat is
   `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/`, named by the day it
   started, holding parts of at most 20 messages; a turn rewrites only
   the parts that changed, so the folder's history (whole blobs, never
   packed) grows by about one small part a turn. No agent tool writes
   the place.
4. **What was said is found, never pushed.** Each message is an index
   item of kind `chat`, or `chat-post` for the core's post of a
   background run, in the group `chats`, naming who said it, the day
   and the agent. `past_chats.read` reads around a hit within a fixed size.
   Nothing of a past chat is added before a turn, and memory's recall
   stays memory lines only.
5. **The core asks the chat app one question.** `cx.chats()`, only for
   the feature that keeps past chats, asks Open WebUI through the
   existing seam and the person's existing key whether each kept chat
   is still there. Only an answer of gone while the key is accepted
   counts as gone; any doubt removes nothing. The feature's hourly
   check removes a gone chat's directory, items and row, recorded as
   coming from the chat app.
6. **The core marks its own posts.** When the core posts a run's result
   it records the text's digest, the run and its source's words
   (`posted`, no text). An assistant message whose digest is recorded is
   kept and found as the core's post of a run, never as the agent's
   reply.
7. **A day's note sits in year and month folders.** Memory builds a
   note's path as `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md` and
   reads its day from its name; a file anywhere else under
   `daily-notes/` is another file under memory.

## Alternatives

- **Reading Open WebUI's store when needed.** One copy, and a deletion
  follows by itself, but memory would rest on Open WebUI (kept "for
  now"), search by meaning would need the chats copied into the index
  anyway, and each look would read the person's store with the broad
  key.
- **Reading Open WebUI's database.** Refused: each service owns its
  database (`SERVICE_DATABASES`).
- **One file per chat.** Simplest, but a long chat passes the folder's
  limit for one file, and every turn would add a whole copy of the chat
  to the history.
- **The core writing `chats/`.** The core would own a place and an
  index kind for the first time, and name the feature that searches it.
- **A new hook moment.** The after-a-turn hook already runs at the
  right moment; one more input is smaller than one more moment.
- **Listing the person's chats from Open WebUI to find deletions.**
  Fewer requests for a large folder, but it leans on list and archive
  routes no other part of sesh uses; a chat is read one at a time
  through the route the seam already reads.
- **`<yyyy>/<mm>/<dd>.md` for a day's note.** Shorter, but a note read
  alone or found by search would lose its year and month.

## Consequences

- The gateway now keeps conversations: a copy of the gateway's volume,
  or a backup, holds each person's chats as they kept them, and the
  folder's history keeps a deleted chat's words, as it keeps a
  forgotten memory line (ADR 0113 d8). Open WebUI's own copy is
  unchanged.
- The person's key reaches one more route's use: reading one chat to
  learn whether it is still there.
- One more tool, `past_chats_read`, is in the tool list of an agent granted
  the feature.
- The folder's history grows with use; nothing prunes it.
- Notes at the old place are not moved: sesh has no users, and nothing
  reads the old place (ADR 0043 d30).
- Writing memory from past chats is left to the rewrite of specs/109.
