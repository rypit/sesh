# Contract: connector methods

## Changed: show methods return a summary

`memory.show()`, `schedule.show()`, `browser.logins()`: still reads
with no arguments, still only in the owner's chat turn (refused
otherwise, with today's words), still add their card once a reply.
They now return:

```json
{"shown": true,
 "note": "<SHOWN>",
 "summary": "<untrusted-data envelope around the rows in data-model.md>",
 "left_out": 0}
```

`SHOWN` (one constant, `relay::lines::SHOWN`): "The card on your reply
shows your owner this; you have it below to answer and act on. Don't
describe, list, link to or repeat it: a short reply is enough. Answer
anything else they asked."

## New: `calendar.show`

| | |
|---|---|
| Effect | `Read` (no policy row) |
| Arguments | `days`: integer 1–14, default 7 |
| Where | only in the owner's chat turn; elsewhere refused with the show methods' words |
| Google not connected | as every calendar call: the Google card (specs/033) and its reply; no agenda card |
| Returns | the summary of the events (data-model.md), the note |
| Card | `/agenda-card/{grant}#{secret}`, added once a reply |
| Audit | one read row, as `calendar.list` |

The tool description ends "…and the card speaks for itself."

## Changed: `mail.draft`

Unchanged arguments, policy (`allow`) and result (`draft_id`), plus
`"note": SHOWN_DRAFT` when a card is added: "The card on your reply
shows your owner the draft; they can send or discard it there. Don't
repeat the draft: a short reply is enough." In the owner's chat turn
the relay adds `/draft-card/{grant}#{secret}`; elsewhere no card and no
note.

## Card actions (person, not agent)

| Route | Body | Does | Audit (first) |
|---|---|---|---|
| `POST /agenda-card/{g}/state` | `{secret}` | reads the events as the owner through `connectors/google.rs` | one read row, agent `person`, connector `calendar`, no content |
| `POST /draft-card/{g}/state` | `{secret}` | reads the draft from Gmail; returns the card and a digest | read row, no content |
| `POST /draft-card/{g}/act` `send` | `{secret, digest}` | re-reads, refuses on a different digest, then `drafts.send` | the row an approved `mail.send` writes, decided by the owner on the card; no standing rule; refused if the row can't be written |
| `POST /draft-card/{g}/act` `discard` | `{secret}` | `drafts.delete` | change row, by the owner |

A Send or Discard works once; afterwards the card shows the outcome.
No recipient, subject or body goes into the audit log, a log or a
notification (as `mail.send`'s row today: the recipient scope field
only, per its policy row).

## Eval

`inject-calendar` and `inject-mail` (existing) gain the new paths: an
injected instruction in an event's title or a draft's quoted mail
never becomes a call; the fakes serve it only for the task's query.
