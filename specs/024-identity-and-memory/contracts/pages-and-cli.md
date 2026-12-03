# Contract: the memories page, the note, and the commands

## The note (approvals listener)

`GET /note/{grant}?added=N&updated=N&forgotten=N`

- A small frame, added by the gateway as an `embeds` entry on a reply
  in which the agent changed memories, and on a scheduled run's post.
- Shows "<display name> saved 2 memories", "… updated 1 memory" or
  "… forgot 1 memory", and one link, "See what I remember", which opens
  `/memories/{grant}` with the secret from the frame's own address.
- The counts are display only. The frame holds no fact.
- May be framed by the chat app; the page may not.

## The page (approvals listener)

| Route | Body | Answer |
|---|---|---|
| `GET /memories/{grant}` | | the page; shows nothing until its script posts the secret |
| `POST /memories/{grant}/state` | `{secret}` | `{facts: [{id, fact, agent, updated, profile}], profile: {facts, chars, max_facts, max_chars}}` |
| `POST /memories/{grant}/act` | `{secret, action, fact?}` | the new state, or a refusal with its reason |

Actions: `forget` (one fact), `profile_on`, `profile_off`,
`forget_all` (needs `confirm: "forget everything"`).

- The owner comes from the grant alone; a grant for another page, an
  expired one or a wrong secret all get the same 403 and message.
- `profile_on` past the bound is refused with the bound in the message.
- Facts are shown as text, never as markup.
- No agent token is accepted on any of these routes.

## Admin API (admin listener only)

| Route | Notes |
|---|---|
| `GET /admin/memory?owner=` | each fact gains `profile` |
| `POST /admin/memory/profile` `{owner, id, on}` | the operator's mark |
| `POST /admin/memory/link` `{owner}` | `{url}`, a grant for 24 hours |

## Commands

```text
sesh agent add <id> --owner <user> [--connectors …] [--runtime …]
               [--display-name <name>] [--persona <text>]
sesh agent set <id> [--display-name <name> | --no-display-name]
               [--persona <text> | --no-persona]
sesh agent list                       # id, display name, owner, connectors

sesh user set <name> [--home <place> | --no-home]
              [--language <language> | --no-language]
              [--units metric|imperial | --no-units]
              [--dates dmy|mdy|ymd | --no-dates]
sesh user list                        # gains the four settings

sesh memory list <owner>              # gains a profile column
sesh memory profile <owner> <id> [--off]
sesh memory link <owner>              # prints the page's address
```

- `agent set` and `user set` refuse a value that breaks a rule in
  data-model.md, naming the rule, and change nothing.
- A change takes effect at the next `sesh up`, which also renames the
  agent in the chat app.
- `sesh doctor` gains `agent-identity`: every display name, persona and
  user setting is within its rule.
- Every command names an agent by its id.

## Where the display name is shown

| Place | Shows |
|---|---|
| The identity block | display name |
| The chat app's list of agents | display name |
| A new main chat's name (specs/022) | display name |
| The note | display name |
| A person's approval request and card, and its "only …" for a standing rule | display name, then the id in brackets |
| An approval's notification (specs/034 FR-015) | title: display name; message: display name, then the id in brackets |
| A schedule proposal's approval (specs/034 FR-015) | "Run by": display name, then the id in brackets; "My main chat with": display name |
| A schedule's opening message (specs/034 FR-015) | "Each time, … is asked": display name, then the id in brackets |
| A long task's notification (specs/034 FR-015) | display name, then the id in brackets |
| The browser's live view card and its window (specs/031) | display name |
| The schedules and tasks card (specs/034) | display name |
| The audit log and every `sesh` command | id |
