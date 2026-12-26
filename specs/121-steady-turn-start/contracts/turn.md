# Contract: what the runtime sends the model for one turn

The gateway's request to the runtime is unchanged in shape (ADR 0109
d2): system messages in one order (identity, time, context, a
background run's words, notices), then a chat's own messages or a
background run's request. This contract is what the runtime makes of
it for the model.

## Taken out of the system messages

| Block | Found by | Goes to |
|---|---|---|
| Time | starts with `sesh_core::NOW_PREFIX` | the latest message's opening |
| Context | starts with `sesh_core::CONTEXT_HEADER` | the start of the kept history |
| Notices | starts with `sesh_core::NOTICES_HEADER` | the latest message's opening, after the time |

Only the first of each is taken; any other system message starting the
same way is dropped (the chat app can't add one). Every other system
message is instructions, joined in order.

## The request

```text
instructions:  identity · [background words] · [chat app's system text]
messages:
  user:       [context]\n\n<first kept message's text>   ← first kept
  …           (kept history, unchanged)
  user:       <time>\n\n[notices]\n\n<person's words>       ← latest
```

- When the first kept message is the latest, it reads: time, notices,
  context, the person's words.
- When the kept history doesn't start with a user message (a chat sent
  whole that opens with a posted result), the context is a user
  message of its own before it.
- Empty blocks are left out with their blank line.

## The cut (`budget.js` `steadyCut`)

```text
steadyCut(messages, { room, step, max, size }) -> kept messages
```

- `size(m)`: estimated tokens of `m.content` (limit known) or its
  characters (limit unknown).
- Candidates: index 0; for k = 1, 2, …, the first index `i` with
  `Σ size(messages[0..i]) ≥ k·step`, moved on to the next `user`
  message; and, for the count, `k·⌊max/2⌋` moved on the same way.
- Kept: `messages[c..]` for the first candidate `c` whose part fits
  `room` and `max`; the later of the size cut and the count cut; at
  most the latest message's index (which is always kept).
- Whole: if everything fits, `c = 0`, as today.
- Pure: the same arguments give the same result.

## The plan (`budget.js` `plan`, limit known)

```text
plan({ limit, instructions, toolsText, messages, context, opening })
  -> { tooLong } | { messages, toolRoom }
```

- `fixed = tokens(instructions) + tokens(toolsText) + replyReserve(limit)`.
- `left = limit − fixed`; `share = ⌊left/2⌋`; `step = ⌊share/2⌋`.
- `room = max(latest, share − tokens(context))`.
- `context` is first fitted to `min(⌊limit/4⌋, limit − fixed −
  tokens(opening) − latest)` (`fitContext`, whole lines from its
  start).
- Too long when `fixed + tokens(opening) + latest > limit`, as today
  (where today the opening and the context counted in the latest).
- `toolRoom = left − used − tokens(context) − tokens(opening)`.

## The no-limit path (`chat.js` `toPrompt`)

- The same `steadyCut` with `size` = characters, `room` 24,000, `step`
  12,000, `max` 40; the context is not counted, as today.
