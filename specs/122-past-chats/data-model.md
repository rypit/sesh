# Data model: Past chats kept in each person's folder

## In the person's folder (the truth)

### A kept chat: `chats/<yyyy>/<mm>/<yyyy-mm-dd>-<chat id>/`

- Named by the day the chat started (the owner's time zone) and the
  chat's id (letters, digits and `-`, at most 64, as `stored_chat`
  accepts).
- Holds parts `001.md`, `002.md`, … Each part holds at most 20
  messages, in order.

### A part: `NNN.md`

Header (`folders::header`):

| Key | In | Value |
|-----|----|-------|
| `chat` | every part | the chat's id |
| `first` | every part | the number of its first message (1, 21, 41, …) |
| `agents` | `001.md` | the agents that spoke in the chat, by id, comma-separated |
| `started` | `001.md` | when the chat was first kept (RFC 3339, the owner's time zone) |
| `changed` | `001.md` | when it was last kept |

Body: each message as

```text
## You · 2026-12-25 09:14
the person's words

## main · 09:14
the agent's words
[card shown: weather]

## sesh, a run's post · Your schedule · 07:00
the post's words
```

- Who: `You` (the person), the agent's id, or `sesh, a run's post`
  with the run's source words.
- When: the day and time the message was first kept; the day is left
  out when it is the same as the message before.
- Markers, each on a line of its own: `[card shown: <kind>]` (or
  `[card shown]` where no kind can be read), `[file attached: <name>]`,
  `[cut: longer than sesh keeps]`.
- What a message says is data: a heading-like line inside a message is
  written with a leading space so it never reads as a message's
  heading when the part is read back.

Validation: a part reads back to the same messages it was written
from (a round-trip test); a part that does not read is still indexed
as plain text under `chat` until its next turn rewrites it.

### A day's note: `memory/daily-notes/<yyyy>/<mm>/<yyyy-mm-dd>.md` (memory, moved)

- What it holds is unchanged from spec 119 (the day's lines, then
  sesh's sections for runs).
- `yyyy` and `mm` are the year and month of the date in its name; a
  file whose folders do not match its name, or one straight under
  `daily-notes/`, is not a day's note (another file under memory).
- The day a search result or the card names is read from the name.

## In Postgres (built from the files, or the core's record)

### `chats_kept` (feature `past_chats`; owner under forced row-level security)

| Column | Meaning |
|--------|---------|
| `owner` | the person |
| `chat` | the chat's id |
| `started` | the day the chat started (names its directory) |
| `agents` | the agents that spoke in it |
| `parts` | per part: its number of messages and a digest of their text |
| `times` | per message: a digest of its text and the time first kept |
| `changed` | when it was last kept |

No words. Rebuilt from the files by the place's `changed` function.

### `posted` (core; owner under forced row-level security)

| Column | Meaning |
|--------|---------|
| `owner` | the person |
| `digest` | the digest of the text the core posted |
| `run` | the run whose result it was |
| `called` | the run's source words (`Your schedule`) |
| `at` | when it was posted |

No text. A row older than a year is removed by the core's
housekeeping.

### Index items (`index_items`, existing)

| Kind | Ref | Title | Fields | Body |
|------|-----|-------|--------|------|
| `chat` | `<chat id>#<n>` | who, the day | `who`, `agent`, `at` | the message's words |
| `chat-post` | `<chat id>#<n>` | the source words, the day | `called`, `agent`, `at` | the post's words |

Both in the group `chats`. `about` names who, the day and time and the
agent; `read` gives `past_chats.read({chat: "<chat id>", from: <n>})`.

## In memory only (the turn)

### `Said` (core, `core/runs/turn/said.rs`)

- `chat`: the stored chat id.
- `agent`: the run's agent.
- `at`: the turn's time.
- `messages`: in order, each `{ who: Person | Agent | Post(called),
  text, markers }`, from the cleaned request and then the checked
  reply.

Built only for a chat turn with a stored chat id that ended with a
reply; given only to the feature that declares `Keeps::chats`.

## State of a kept chat

```text
(not kept) --turn ends with a reply--> kept
kept --turn ends with a reply--> kept (changed parts rewritten)
kept --turn fails / no reply--> kept (unchanged)
kept --Open WebUI says gone at the check--> removed (history keeps it)
kept --Open WebUI down or odd at the check--> kept
kept --hand edit or delete, folder check--> kept as it now stands / removed
removed --a turn of the same chat ends with a reply--> kept again
```
