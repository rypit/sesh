# 0116. What changes from one turn to the next comes after what stays, so the model's server keeps the rest

- **Status**: Proposed
- **Date**: 2026-12-25
- **Feature**: specs/121-steady-turn-start
- **Supersedes / Amends**: amends ADR 0109 (decision 2: the gateway's
  notices are still written in its one order, but the model reads them
  with the latest message, not as system text); amends specs/071's
  place for the context (the start of the kept history, not the latest
  message); changes specs/030's cut of a long chat (the newest messages
  that fit) to a cut in steady steps

## Context

A local model's server (oMLX, llama.cpp and most others) keeps what it
read of the request before and reads a new request only from its first
difference. On main after spec 120 three things moved the start of a
long chat's request on most turns:

1. The runtime cut the history to the newest messages that fit its
   share, so once a chat was past it the first kept message changed
   every turn and the whole kept history was read again.
2. The gateway's notices were system text, there on one turn and gone
   the next: two whole reads each time.
3. The context block opened the latest message, and memory's part of it
   ended with lines searched for that message: it was read again every
   turn and couldn't stay anywhere it would be the same.

The owner chose, on 2026-12-25, to drop the searched lines, to put
memory's notes at the start of the kept chat, to cut a long chat back to
half its share, and to put the notices with the latest message.

## Decision

1. **Memory searches nothing for the person's message before a turn.**
   Its notes are the long-term file and the lists of pages; the agent
   recalls the rest with `memory.recall`, which memory's words say.
2. **A long chat is cut in steady steps.** The cut points sit at fixed
   places in the conversation, half a share apart (and half the most
   messages apart); the first point whose kept part fits is taken. The
   share and its step come from the instructions, the tools and the
   reply's reserve alone; the context comes out of the room, never the
   step, so a change to memory moves no point. The runtime keeps
   nothing between turns: the cut comes from the messages alone.
3. **The context opens the first kept message**, in a user turn under
   its untrusted heading, never in the system text (threat model F8
   holds). A history that doesn't start with a user turn gets it as a
   turn of its own before it.
4. **The latest message opens with the time, then the notices.** The
   runtime finds the notices by `sesh_core::NOTICES_HEADER`, as it finds
   the time and the context; the system text is the same on every turn
   while the agent's set-up and the chat app's system text are.
5. **The gateway writes its lines as before** (ADR 0109 d2): one order,
   one writer. The runtime, which plans each turn against the window,
   places them. The eval's harness, which stands in for the runtime on a
   test stack, places them the same way.

## Consequences

- In a long chat the server reads only the newest messages on most
  turns; it reads the kept history again when the cut moves (once every
  half share), and from the start of the history when memory or the
  conversation's files change.
- The model sees between half and all of the history's share, where it
  saw nearly all of it; the person loses nothing, only the model's view
  of an old part of the chat.
- A small model may recall less often than the gateway searched for it;
  the eval's memory cases show it on the owner's model.
- A notice now sits in a user turn, where text in the person's message,
  a pasted mail or a file could imitate one. Nothing rests on a notice:
  every ask is held and answered at the gateway and a stored call runs
  only through `Kernel::stored`, so an imitated notice gives the agent
  no way to act. The notices keep a heading of their own, apart from the
  untrusted context.

## Alternatives considered

- The context in the system text: fastest, and it makes agents' and
  outside sources' words read as instructions (F8). Refused.
- The context with the latest message, as before: read every turn.
- Cutting back to three quarters: keeps more history, moves the cut and
  reads everything again twice as often. The owner chose half.
- Keeping the cut point in the runtime: it holds no chat, and a restart
  would lose it.
- Summarising what is cut: sesh stores no conversations, and it costs a
  model call.
