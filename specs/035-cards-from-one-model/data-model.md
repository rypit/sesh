# Data model: Cards from one model

**Feature**: specs/035-cards-from-one-model · No schema change
(`SCHEMA_VERSION` stays 10). Everything here is types in code.

## Card

| Field | Type | Rule |
|---|---|---|
| `label` | `Words` | the small grey label (`.who`): "Memory", "Calendar", … |
| `blocks` | `Vec<Block>` | in order |
| `poll` | `Option<u16>` seconds | approval 3, Google 4, else none |
| `icon` | `Icon` | from `CardKind::icon()` (approval: from the asking connector); never set from outside text |

## Icon

A closed enum, each variant a Material Symbols name and its codepoint
(`Icon::Mail` → `mail`, …), rendered as
`<span class="ico ico-mail" aria-hidden=true></span>` before the
label; the style maps `.ico-mail::before{content:"\e158"}` (codepoints
from the font's own codepoints file at subsetting). Variants: `Mail`,
`CalendarMonth`, `Language`, `EventRepeat`, `RssFeed`, `VerifiedUser`,
`Psychology`, `Key`, `Password`, `LockOpen`, `AddLink`, `EditNote`,
`Warning` (and, for later row states, `Schedule`, `CheckCircle`,
`Cancel`, `PauseCircle`).

A card is drawn twice from the same definition: the shell (label,
"Loading…") on `GET`, the whole card as the `html` of `/state` and of
every action's answer.

## Words and Outside

- **`Words`**: `&'static str`, or `Words::fill(template, slots)` where
  the template is `&'static str` and each slot is a number, a time, a
  validated host name or another `Words`. Never a `String`.
- **`Outside`**: a `String` that came from an agent or from outside
  (memory text, a schedule's name and request, a task's title, an
  event, a mail). Constructed only by `Outside::new(text, max_chars)`,
  which bounds it; rendered only by the one escape: `& < > " '`
  escaped, hidden and direction characters shown as visible markers,
  wrapped in `<bdi dir=auto>`, pre-wrapped where multi-line.
- **`Line`**: a sequence of `Words` and `Outside` pieces, for a note or
  a row's sub-line.

`Outside` can't be a label, a heading's fixed part, a button, an
attribute or a link: no `Block` field accepts it there.

## Block (closed)

| Block | Fields | Used by |
|---|---|---|
| `Heading` | `Line` (a heading may carry outside text in its marked place, e.g. a schedule's name) | all |
| `Subheading` | `Words` | memory, schedules |
| `Note` | `Line` | all |
| `Warn` | `Words` | approval |
| `Quote` | `Outside` | memory (a fact), schedules (a request), mail (a body) |
| `Fields` | `Vec<(Words, Value)>`, `Value` = `Outside` or `Words` or time | approval, mail draft |
| `List` | `Vec<Row>`, `more: u32` | memory, schedules, logins, agenda |
| `Steps` | `Vec<Line>` | schedules (a task's steps), memory (history) |
| `Details` | `key`, `summary: Words`, `open: bool`, `blocks` | approval, memory, schedules, site login |
| `Form` | `Vec<Field>`: Text, Password, Time, Number, Checkbox, Radio, TextArea; each `id`, `label: Words`, value, limits | approval (choices, scope), schedules (settings), site login, memory (edit) |
| `Buttons` | `Vec<Action>`, `expires: Option<Time>` | all with actions |
| `Code` | `Words` | Google (the operator's command) |
| `Time` | instant, style (date / date and time / relative) | memory, logins, agenda |
| `Day` | a date heading in the person's locale | agenda |
| `Live` | the live view's image stream | live view only |

## Row

| Field | Type |
|---|---|
| `title` | `Line` |
| `sub` | `Option<Line>` |
| `actions` | `Vec<Action>` |
| `more` | `Vec<Action>`: the less-used ones, behind the row's own "More" disclosure (drawn as `Details` is) |
| `id` | a string the handler gives back (a fact id, a schedule id, a site) |

## Action

| Field | Type | Rule |
|---|---|---|
| `verb` | `&'static str` | the existing handler's `action` value; unchanged |
| `label` | `Words` | |
| `style` | `Main`, `Alt`, `Small`, `Danger { ask: Words, go: Words, keep: Words }` | `Danger` is the one two-tap confirm |
| `target` | `Post { path: CardPath, collect: &[field id] }`, `Replace { path, kind }` or `Toggle` (a group's second face, the memory card's editor) | `path` is the card's own handler; the owner comes from the grant alone |

## CardKind

One enum, one row a kind: its framed prefix (in `pages::framed_page`),
its grant kind and lifetime, its `relay::lines::LINES` row, and the
address builder (one function, `card::address(kind, grant, secret)`,
replacing seven; `card::address(base, kind, rest, secret)` in the code).

| Kind | Prefix | Grant | Lifetime |
|---|---|---|---|
| Approval | `/card/` | approval card | until decided |
| Note | `/note/` | none (counts in the query) | — |
| Memory | `/memory-card/` | page grant, Memories | 1 h |
| Schedules | `/schedules-card/`, `/frame/` | page grant, Schedules | 30 d |
| Logins | `/logins-card/` | page grant, Logins | 1 h |
| SiteLogin | `/credential-card/` | one-time form | 15 min |
| TaskLogin | `/task-login/` | schedules grant | 30 d |
| Google | `/google-card/` | consent link | its own |
| Live | `/live/` | live grant | the session |
| **Agenda** (new) | `/agenda-card/` | page grant, Agenda (its number of days held in memory, `pages::CardGrants`) | 1 h |
| **Draft** (new) | `/draft-card/` | draft grant: owner, agent, draft id (in memory, `pages::CardGrants`) | 1 h, Send/Discard once |

## Summary (what the agent gets)

`{"shown": true, "note": SHOWN, "summary": {…}, "left_out": n}`, the
outside parts inside the untrusted-data envelope every outside read
uses. Bounds (constants): 40 rows, 300 characters a text, 8 000
characters in all.

| Method | `summary` |
|---|---|
| `memory.show` | `[{id, text, profile: bool}]`, count |
| `schedule.show` | `schedules: [{id, name, state, next_run}]`, `tasks: [{id, title, state}]` |
| `browser.logins` | `sites: [host]` (validated host names only) |
| `calendar.show` | `from`, `days`, `events: [{id, date, start, end, title, place}]` (one flat list, so the row bound counts events) |
| `mail.draft` | `draft_id` and the note `SHOWN_DRAFT` (the agent wrote the draft; contracts/methods.md) |

## State transitions

- **Draft card**: `shown` → `sent` (Send: audited, re-read matches,
  `drafts.send`) | `discarded` (audited, `drafts.delete`) | `changed`
  (re-read differs: the card reloads with the new text, no action) |
  `gone` (draft deleted elsewhere, grant expired).
- **Agenda card**: read-only; reload re-reads the calendar.
