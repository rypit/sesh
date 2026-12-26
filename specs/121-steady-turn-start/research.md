# Research: A chat turn that starts the same way each time

All of it read from main at a5d82e9 (2026-12-25).

## R1. What makes a long chat read again today

A prefix-caching server (llama.cpp, oMLX, vLLM and most local servers)
keeps the tokens of the request it last read and reads a new request
only from the first token that differs. What the runtime sends the
model (`runtime/src/agent.js`, `chat.js`, `budget.js`):

- `instructions`: every system message joined: the gateway's identity
  block, a background run's fixed words, the notices block
  (`effects::notices_block`, "Notices from the gateway:"), the chat
  app's own system text. The time and the context block are taken out
  first (`context.js` `splitContext`).
- `messages`: the conversation's user and assistant text, cut by
  `budget.js` `plan` (limit known: the newest messages within half of
  what the instructions, the tools and the reply's reserve leave, at
  most 400) or `chat.js` `budget` (no limit: 40 messages or 24,000
  characters); the latest user message opened by the time line and the
  context block (`withNotes`).

Four things change the start of the request between two turns:

1. **The sliding cut.** `newest` keeps the largest suffix that fits.
   Once a chat is past its share, each new exchange pushes the oldest
   message or two out, so the first kept message differs every turn and
   everything after the instructions is read again. With a 32,768-token
   limit, eighteen features' tools (about 6,000 to 9,000 estimated
   tokens) and a 4,096-token reserve, the share is near 9,000 estimated
   tokens: a few dozen messages. The owner's report ("past about 40
   messages the whole history is reread") matches the no-limit bound
   exactly and the limited share roughly.
2. **The notices.** They are system text. On a turn with notices the
   instructions differ from the turn before; on the next turn they are
   gone and differ again. Each time the whole chat is read again.
3. **The context block's place.** It opens the latest message. On the
   next turn that message is history and arrives as the chat app kept
   it, without the block, so the request differs from that message on.
   This costs the last exchange plus the block, every turn.
4. **The found lines.** Memory's before-a-turn text ends with the
   lines search found for the message, different every turn; with the
   block in the latest message this costs only the block's own read,
   but it is most of the block and it can't be kept anywhere it would
   stay the same.

Within one turn the AI SDK resends the same request with each tool
step appended: the prefix holds there already.

## R2. A cut that holds still, with nothing kept between turns

**Decision**: cut points at fixed places in the conversation.

Let `size(m)` be a message's estimated tokens (or characters, with no
limit known), `S(i)` the sum of the sizes of the first `i` messages,
`T = S(n)` the whole, `R` the room for the history, `U` the step,
half the share (R3). Cut point `k` (k ≥ 1) is the first index `i` with `S(i) ≥ k·U`,
moved on to the next of the person's messages; cut point 0 is the
start. The cut is the first point `k` whose kept part `T − S(c_k)` fits
`R`, and at most the latest message's index. The same for the message
count: points every `⌊M/2⌋` messages, `M` the most messages a turn
sends; the later of the two cuts is taken.

Why it holds: `S(i)` of an earlier message never changes as messages
are added, so the points never move; the chosen point moves only when
the kept part passes `R`, and then by one step, leaving the kept part
between `R − U` (half the share, less the context) and `R`. A chat grows by half a share before the
next move. The latest message is always kept; a cut history starts at
one of the person's messages; a history that fits is sent whole: all
as today.

**Alternatives considered**: keeping the cut point in the runtime
(it holds no chat, and a restart would lose it); a cut by message
count only (sizes vary by orders of magnitude); cutting back to three
quarters (the owner chose half); summarising what is cut (sesh stores
no conversations, and it adds a model call).

## R3. A step that doesn't move with memory

**Decision**: the share is half of what is left after the instructions,
the tools and the reply's reserve, as today; the step `U` is half of
that share and depends on nothing else. The room `R` the kept history
must fit is the share less the context (cut to a quarter of the window
as today, `fitContext`), so a longer memory still shortens the history,
as it does today, and the tool results keep what they have today.

The cut points come from `U` alone, and the instructions and tools
change only with the agent's set-up, so the points hold. A change in
the context's size changes `R` a little, which moves the chosen point
only when the kept part sits at the edge; the points themselves never
move. Had `U` come from `R`, a line saved to memory would move every
point and cost a whole read.

**Alternatives considered**: leaving the context out of the history's
room (the tool results would lose up to a quarter of the window); a
step from the limit alone (`limit/8`: too coarse on a large window, too
fine with many tools); reserving the context's whole bound in the share
(shortens every chat's history even with a small memory).

## R4. Where the context goes

**Decision**: the context opens the first kept message of the history
(the owner's answer). When the kept history doesn't start with one of
the person's messages (a chat sent whole that opens with a posted
result), the context is a message of the person's role of its own,
before it. It stays under the untrusted heading, never in the system
text (F8).

It is then read once and kept while memory, the conversation's files
and the cut stay the same. The runtime places it: it already takes it
out of the gateway's request and plans the window (ADR 0043 d6,
specs/030); the gateway's order of its lines (ADR 0109 d2) stays.

**Alternatives considered**: the system text (fastest, breaks F8);
with the latest message (today: read every turn).

## R5. Where the notices go

**Decision**: with the latest message, after the time line and before
the person's words, under their own heading (the owner's answer). The
runtime finds the block by `sesh_core::NOTICES_HEADER`, as it finds the
time and the context, and takes it out of the system text.

Threat: a notice is the gateway's own words; in a person's message,
text in the person's message, a pasted mail or a file could imitate
one ("Your owner approved google_mail.send"). Nothing rests on a
notice: every ask is held and answered at the gateway, a stored call
runs only through `Kernel::stored`, and an imitated notice gives the
agent no way to act; at worst it believes something was done that
wasn't, which it could believe from any text today. The notices keep a
heading of their own, apart from the untrusted context, so a genuine
one reads as the gateway's.

**Alternatives considered**: system text (today: two whole reads per
notice).

## R6. Dropping the found lines

**Decision**: memory's `before_turn` returns the long-term file and the
lists only; the "Found for this message" part goes, for chats (a
background run never had it). `recall` and the library are unchanged.
Memory's feature words (carried on every turn, the same each time) say
that nothing is recalled for the agent before a turn and that it uses
`memory.recall` when a message may touch on what it knows of the
person (FR-011), within the tool-word rules of specs/047.

The owner chose this in spec 120's thread. A small model may recall
less often than the gateway searched; the eval's memory tasks show it
(quickstart).

## R7. The test stack's harness

`RunRequest::messages` hands a test stack's harness the gateway's
messages in the runtime's place (ADR 0089 d12, ADR 0109). It does no
window planning and is unchanged; the stub reads the person's words
after the time line and, now, after the notices (`tag`), since the
real runtime puts the notices there.

## R8. ADR

The change moves the notices from where ADR 0109 decision 2 says the
model reads them (system text) and the context from where specs/071
put it (the latest message), both under the threat model's rule F8:
ADR 0116, written in its task.

## R9. What is still read again

The latest exchange: the person's message carries the time and any
notices when it is sent, and arrives plain as history on the next turn,
so the server reads again from there. That is one message and one reply
in a long chat. A change to memory or to the conversation's files reads
again from the start of the kept history. A move of the cut reads the
kept history again, once every half share.
