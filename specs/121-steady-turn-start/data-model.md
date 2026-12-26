# Data Model: A chat turn that starts the same way each time

Nothing is stored. These are the parts of one turn's request as the
runtime builds it from what the gateway sent (research R1 to R5).

## Share

- **What**: the room a turn gives the chat's history.
- **Limit known**: `⌊(limit − instructions − tools − reply reserve) / 2⌋`
  estimated tokens, as today (specs/030); at most 400 messages.
- **Limit unknown**: 24,000 characters and 40 messages, as today.
- **Depends on**: the agent's set-up only (its instructions, tools and
  the operator's limit), never on the context or the conversation.

## Step

- **What**: how far apart the cut points are: half the share, in its
  unit (tokens or characters), and half the most messages.
- **Rule**: fixed for a chat while the share is (research R3).

## Room

- **What**: what the kept history must fit: the share less the context
  (limit known); the share (limit unknown, as today, the context not
  counted).

## Cut point

- **What**: the first message of the history the model is sent.
- **Candidates**: point 0 is the conversation's start; point `k` is the
  first message at which the sizes of the messages before it reach `k`
  steps, moved on to the next of the person's messages; likewise every
  half of the most messages.
- **Chosen**: the first candidate whose kept part fits the room and the
  most messages (the later of the two), never past the latest message.
- **Invariants**: the same conversation and share give the same point;
  adding messages moves it only when the kept part would no longer fit,
  and then to the next candidate that fits; the kept part is then at
  most half the share (plus the newest exchange); a kept history starts
  at one of the person's messages unless it is the whole conversation;
  the latest message is always kept.

## Context

- **What**: the gateway's notes for the turn: memory's long-term file
  and lists of pages, the conversation's files. Untrusted data under
  `sesh_core::CONTEXT_HEADER`.
- **Changes**: memory's found lines are gone (FR-001).
- **Place**: opens the first kept message, or is a message of the
  person's role of its own before the kept history when that doesn't
  start with one of the person's messages.
- **Bound**: a quarter of the window, cut from its end (`fitContext`),
  as today.

## Latest message's opening

- **What**: the gateway's time line (`sesh_core::NOW_PREFIX`), then the
  notices block (`sesh_core::NOTICES_HEADER`) when there is one, then
  the person's words.
- **Changes from turn to turn**: always (the time); it is the only part
  of the request that does, besides the new messages.

## Notices

- **What**: the gateway's own news for the agent in its fixed words
  (an ask's outcome, a change a restart left unknown, a session given
  back), each told once.
- **Place**: the latest message's opening, never the system text.

## System text (instructions)

- **What**: the identity block, a background run's fixed words, the
  chat app's own system text.
- **Invariant**: the same on every turn of a chat while the agent's
  set-up and the chat app's system text are (FR-006).
