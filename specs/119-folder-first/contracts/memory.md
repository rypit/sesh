# Contract: memory on files

## Place

`memory/`: `MEMORY.md`, `people/`, `subjects/`, `daily-notes/`. Edit
action: `edit`.

## Tools

| Tool | Arguments | Where | Asks |
|------|-----------|-------|------|
| `memory_remember` | `fact`; `about?` a person; `subject?` a subject; `lasting?` | any run | only for `lasting` |
| `memory_recall` | `query`, `limit?` | any run | no |
| `memory_read` | `file`, `from?` a line | any run | no |
| `memory_forget` | `ref` | any run | for an entry in `MEMORY.md` |
| `memory_show` | none | chat | no; shows the card |

At most one of `about`, `subject`, `lasting`. With none, the entry
goes to today's note. No tool of an agent's takes a file's whole text
or a version.

### `remember`

The agent's one save call (the owner, 2026-12-24: "One save call").

- The file: `memory/daily-notes/<today>.md`;
  `memory/people/<name>.md`; `memory/subjects/<name>.md`;
  `memory/MEMORY.md`.
- Under the folder's lock (`cx.folder().update`): read the file,
  replace the entry the new text restates (the rule on main: the same
  words, or close in meaning and sharing half the words) where it
  stands, or add the line; write. No version is named.
- A page that does not exist is made, its header's summary the entry's
  first 80 characters; the list is rewritten in the same change.
- `lasting`: asks, the card showing the file's lines before and after;
  no standing rule; over `long_max_words`, refused with `LONG_FULL`
  before anyone is asked. The stored call names the version the card
  was made against; if the file has moved on when the yes comes,
  nothing is written and the person is asked again from the file as
  it stands, so a yes is only ever to the lines they saw.
- In a background run: `about`, `subject` and `lasting` are not taken;
  the entry goes to today's note and the answer says so
  (`noted_only`).
- The stamp is the gateway's (`cx.folder().stamp()`); a stamp-shaped
  ending in `fact` is removed.

### `recall`

Up to `limit` (5; at most 20) entries: `text`, `file`, `line`, `ref`,
`from`, each marked as the person's memory. Search as today (phrases,
words, meaning).

### `read`

Up to 60 lines of a memory file from `from`, with line numbers and how
many lines the file has. Only memory's place.

### `forget`

Removes the line `ref` names, if it still reads as it did, and its
index item, as one change (kind `forgot`). The history keeps the
version before, and is not rewritten (the owner, 2026-12-22). In a
background run, only an entry that run wrote. A line in a section the
gateway wrote is refused.

## The person's and the operator's actions

`edit {file, text, version}` (card, command): the whole file's text,
the person's own, naming the version they were shown; over a newer
version it is refused with the file as it stands; a header that does
not read is refused with the line; an `INDEX.md` is refused for
everyone. `put_back {file, version}`, `forget {ref}`, `list`, `read`,
`reindex`, `forget_all` (commands; `put_back` and `forget` also card
buttons).

## Before a turn

Under `[memory]`, within 4,000 characters:

```text
Long-term (MEMORY.md):
<the file, up to its limit>
People: <name> (<summary>); ...
Subjects: <title> (<summary>); ...
Found for this message:
- <entry> [people/sam.md]
```

A background run gets the first three parts. Every line is as it is in
a file the person can open (SC-001).

## The ledger

`run_ended` adds to today's note a section headed `## HH:MM <source
words>: <name>` whose lines end `(sesh)`: the outcome in fixed words,
one line a change with its feature's words and how it ended, and the
run's summary as quoted outside text. No call's content.

## Cards

`memory` (replaces `list`): the long-term file; people; subjects; the
last seven days' notes and "older"; opening one shows its text, Edit,
History (each change with when, where it came from, before and after,
Put back) and Forget on a selected line. Fixtures hold hostile text in
a name, a summary and an entry. One phone screen each.
