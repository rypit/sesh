# Feature Specification: Cards in place of links

**Feature Branch**: `claude/focused-dijkstra-pmsg4i`

**Created**: 2026-12-03

**Status**: Built

**Input**: Issue #95: "Everything sesh puts in a frame in the chat is a card with one look, and no frame is a bare link."

**Numbering**: `main` holds up to `specs/033`, ADR 0039 and schema step 10 (checked 2026-12-03). This feature is `specs/034`; its ADR is 0040. It adds no schema step.

## Context

sesh puts pages of its own in frames in an Open WebUI chat (ADR 0037).
Six of them are cards: the approval card, the memory card, the live
view, a site login card, the Google card and "Your logins". Two are
still a line with a link:

| Frame | Today |
|---|---|
| `/frame/{grant}`, under the gateway's notes on a schedule, a task's result and a "task started" line | one link, "Manage your schedules", which opens the person's schedules page in a new tab (a scheduled result carries no frame) |
| `/note/{grant}`, under a reply that changed memories | one line and a link, "See what I remember", which puts the memory card in its place |

The cards don't share one look either: the credential cards have their
own stylesheet and button classes, and the approval card, the memory
card and the live view each have theirs.

## User Scenarios & Testing *(mandatory)*

"The person" is always the agent's owner.

### User Story 1 - Pause or cancel a schedule where its result is (Priority: P1)

A scheduled run posts its result into the person's chat. Under it is a
card: the schedule's name, when it runs next, and Pause, Extend and
Cancel. The person taps Pause; the card says it is paused. They never
leave the chat.

**Why this priority**: the schedules frame is the one frame a person
uses most that still sends them to another tab.

**Independent Test**: a scheduled run's post carries the card's
address; the card, opened with its grant, shows that schedule first
and changes it only as the schedules page does, audited the same way.

**Acceptance Scenarios**:

1. **Given** a scheduled result in the chat, **When** it is shown,
   **Then** the card under it names that schedule first, with the
   controls the schedules page offers for it.
2. **Given** the card, **When** the person pauses, resumes, extends or
   cancels a schedule, or cancels a task, **Then** the change is made
   and audited as it is on the page, and the card shows the new state.
3. **Given** Cancel or "Delete this record", **When** it is tapped once,
   **Then** nothing happens but the question "Cancel it" / "Keep" in
   place; only the second tap acts.
4. **Given** an old message whose frame is `/frame/{grant}`, **When** it
   is shown, **Then** it shows the same card.
5. **Given** the card on a phone-width screen, **When** it is shown,
   **Then** it fits with no sideways scrolling.

### User Story 2 - Ask for my schedules (Priority: P2)

The person asks their agent "what have you got scheduled?". The reply
carries the schedules and tasks card. The agent learns nothing of what
is on it.

**Independent Test**: `schedule.show()` in the owner's chat turn adds
the card to the reply and returns nothing about any schedule; outside
it, it fails.

**Acceptance Scenarios**:

1. **Given** the owner's chat turn, **When** the agent calls
   `schedule.show()`, **Then** the reply carries one card and the call
   returns only `{"shown": true}`.
2. **Given** a scheduled run or a task, **When** it calls
   `schedule.show()`, **Then** the call fails and no card is added.

### User Story 3 - The memory note is a card (Priority: P2)

A reply in which the agent saved two memories carries a small card:
"Memory", "max saved 2 memories.", and a button, "See what I
remember", that puts the memory card in its place.

**Independent Test**: the note's page is a card on the shared look,
with the count and a button and no link.

**Acceptance Scenarios**:

1. **Given** a reply that changed memories, **When** its note is shown,
   **Then** it is a card with the count, the agent's display name and
   one button.
2. **Given** the note, **When** the button is used, **Then** the memory
   card replaces it in the same frame.

### User Story 4 - Every card looks the same (Priority: P3)

Every frame sesh adds is a card with the same border, headings and
buttons, in light and dark.

**Independent Test**: every page a frame may show carries the one
frame rule and the one base style, and no link.

**Acceptance Scenarios**:

1. **Given** any page `framed_page` accepts, **When** it is fetched,
   **Then** it carries the shared frame rule and base style and holds
   no `<a ` element.
2. **Given** the credential, Google and logins cards, **When** they are
   shown, **Then** they look exactly as before.

### Edge Cases

- **An expired or wrong grant on the schedules card**: one answer,
  "This card expired. Ask your agent to show your schedules, or open a
  newer message."
- **A focus id that isn't the person's** (`?s=` or `?t=`): ignored; the
  card shows the person's own schedules and tasks.
- **Nothing at all**: "You have no schedules or tasks. Ask <agent> to
  set one up."
- **A task waiting for a login**: its message keeps the login card
  (`/task-login/…`), as today.
- **The note's counts and name in the address**: shown, never trusted:
  bounded, cleaned and escaped, as today.
- **A task that didn't finish**: only a finished task's status line says
  "Finished". One that failed, was cancelled or stopped at its limit
  says so and then "Nothing was changed" or what it changed ("Stopped:
  it failed. Nothing was changed."); one still going says "Nothing has
  been changed yet" or what it changed; on the page, the card and its
  result in the chat, from its steps alone.
- **A second card while a reply streams** (FR-016): the message shows
  both, the first card first; if Open WebUI draws the first card again,
  it shows the same state, since a card keeps its state on the gateway.

## Requirements *(mandatory)*

### Functional Requirements

**One look**

- **FR-001**: A card's look MUST be defined in one place
  (`pages/card.rs`): the frame rule, the base style and the buttons.
  No second copy of the frame rule MUST exist.
- **FR-002**: Buttons MUST follow one convention: a plain `button` is
  the main action, `.alt` is secondary, `.sm` is small, `.danger` and
  `.sure-go` are for a thing that can't be undone, which takes a second
  tap in place.
- **FR-003**: Every page `framed_page` accepts MUST carry the frame
  rule and the base style and hold no link.

**The schedules and tasks card**

- **FR-004**: `GET /schedules-card/{grant}` MUST serve the card, a
  framed page; `POST /schedules-card/{grant}/state` MUST return its
  HTML, rendered by the gateway, and is not a framed page.
  `GET /frame/{grant}` MUST serve the same card.
- **FR-005**: The card's actions MUST use the schedules page's own
  handlers (those of `/schedules/{grant}/act` and `/settings`, which
  the card reaches at `/schedules-card/{grant}/act` and `/settings`,
  routes that answer a frame with no origin): the same grant, the same
  rules and the same audit rows.
- **FR-006**: The card MUST be opened by the person's schedules page
  grant (`Page::Schedules`, 30 days). A wrong, expired or other page's
  grant MUST get one answer.
- **FR-007**: A focus (`?s=` a schedule, `?t=` a task) MUST only choose
  what is shown first, and MUST be ignored unless it is the grant
  owner's.
- **FR-008**: Every word on the card MUST be the gateway's, except a
  schedule's name and request, a task's title and request and a step's
  summary, which are escaped text set apart, never markup, a heading's
  fixed words, a label or a button. Agents are named by their display
  name.
- **FR-009**: Cancelling a schedule or a task and deleting a task's
  record MUST take a second tap in place.
- **FR-010**: The card MUST tell the chat its height after every render
  and when a section opens or closes, and act on nothing the chat
  sends. It MUST be usable at 358 pixels wide.
- **FR-011**: A scheduled run's result and the gateway's notes on a
  schedule MUST carry the card focused on that schedule, a task's result the card focused on that
  task, and a "task started" line the card with no focus; a card on
  the message right above moves to the newer post (FR-017).

**The memory note**

- **FR-012**: `GET /note/{grant}` MUST keep its address, query and
  grant and be a card: "Memory", one line, and a button that puts the
  memory card in its place. Its counts and name MUST stay bounded,
  cleaned and escaped.

**Asking for the card**

- **FR-013**: `schedule.show()` MUST be a read with no arguments that
  returns `{"shown": true}` and nothing about any schedule, work only
  in the owner's chat turn, and add the card to that turn's reply at
  most once.

**Follow-ups**

- **FR-015**: Wherever an approval names the agent to the person (its
  page and card, the standing rule's "only …", a schedule proposal's
  "Run by" and "My main chat with …", the approval's notification), a
  schedule's opening message ("Each time, … is asked") and
  a long task's notification, the agent MUST be named by its display
  name (`Agent::shown()`, specs/024 FR-003), with the id in brackets
  where the id stood alone, escaped as text; the stored request, the
  audit log and every command keep the id. The approval's fixed words
  (ADR 0038) are unchanged.
- **FR-016**: Every `embeds` event the relay adds to a streamed reply
  MUST carry all of that reply's cards so far, in the order they came,
  each once, and from the second card on MUST say `replace`; the first
  card MUST go out alone, exactly as before. A message the gateway
  posts already carries all its cards in one list, in order.

  *Why, and not one frame per message* (checked 2026-12-03): Open
  WebUI v0.13.5 (the pinned image's built `ResponseMessage`) lays a
  message's embeds in a `flex flex-wrap` row of `w-full` items, so
  stored embeds are one under another, not side by side. What its page
  does wrong is during a reply: it sets the message's embeds to each
  `embeds` event's list, so a card sent alone after another took that
  one's place on the screen (an approval card vanished when the memory
  note came) until the chat was opened again, and it stores the new
  ones before the old. One frame holding the cards in nested frames
  (a "stack" page on the approvals listener) was built and tried in
  Chrome: Open WebUI's frame is sandboxed, so the stack's origin is
  opaque, and a card's `frame-ancestors` can't name it; Chrome refused
  every card in the stack. Making it work would mean a card that any
  site may frame, which ADR 0037 rules out.
- **FR-017**: When the gateway posts about a schedule (a note or a
  run's result) or a task (its result) with that schedule's or task's
  card, and the message right above it in the chat is an assistant's
  message carrying the card for the same schedule or task (the same
  focus, `?s=` or `?t=`), the card MUST move: it is taken off the
  message above, and that message's other cards stay. With anything
  between them (the person's message, a reply, a card for another
  schedule or for none), both keep theirs. If the person writes while
  the post is made and it ends up under their message, the card MUST
  stay on the message above. No schema change: the chat's own history,
  which a post reads anyway, says what is right above.

  *Why move, not leave off* (the rule the follow-up was asked to
  judge): left off the newer post, the card of a quiet chat would stay
  on the first note, days up, while each new result has none; moved,
  the controls are always on the newest post, and consecutive posts
  never show the same card twice. A post after the person wrote keeps
  its own, because the earlier card is then part of an older
  exchange. A "task started" line's card has no focus and is never
  moved or taken.
- **FR-018**: A message's cards MUST NOT reach an agent: the relay
  removes `embeds` from every message it forwards, as it removes files
  (specs/028 FR-003). A card's address carries its secret after the
  `#`. Open WebUI 0.13.5 replays only `id, role, content, output, files,
  contextSummary, usage, model, meta` of a stored message
  (`MESSAGE_REPLAY_KEYS`), so no card reaches an agent today; the relay
  doesn't rely on that.
- **FR-019**: The text the person reads with a card in a chat reply
  MUST be the gateway's: one table, code and not configuration
  (`relay::lines::LINES`), gives each kind of card a chat turn can
  carry one fixed line, or none where the card already says it all.
  The relay writes a kind's line into the reply as its own italic
  `*sesh: …*` line when it adds the card, before the reply's end, in
  the cards' order; a line already in the reply isn't written again.
  No line holds a value an agent wrote (a task's title included), says
  the card is "below" or "under" (Open WebUI draws it above the
  text), or links anywhere, except Google's line, which stays the
  consent link (specs/033 FR-017). The "task started" and "Connect
  Google" lines are rows of the table. The lines:

  | Card | Line |
  |---|---|
  | Approval (`/card/`) | *sesh: nothing is done until you answer on the card.* |
  | Memory note (`/note/`) | none: the card says who saved how many |
  | Memory card (`/memory-card/`, `memory.show()`) | *sesh: your memories are on the card. What you change or forget there counts from your next message.* |
  | Your logins (`/logins-card/`, `browser.logins()`) | *sesh: the sites sesh keeps a login for are on the card; no password is ever shown, to you or to your agent.* |
  | Schedules (`/schedules-card/`, `schedule.show()`) | *sesh: your schedules and tasks are on the card; pause, extend or cancel them there.* |
  | One task started (`task.start`) | *sesh: started in the background. Its result will be posted in the chat; follow or cancel it on the card.* |
  | Several tasks started | *sesh: started in the background. Each result will be posted in the chat; follow or cancel them on the card.* |
  | Live view (`/live/`) | none: the card says to open it to watch or take over |
  | Site login (`/credential-card/`) | *sesh: once it is saved, your agent carries on; if its reply has ended by then, ask it again.* |
  | Google (`/google-card/`) | *sesh: [Connect Google](the consent link) opens Google's own page in a new tab.* |

  The "task started" line no longer repeats the task's title (the
  agent's text, cleaned): the card names the task. A reply that isn't
  streamed carries no card and keeps only the "task started" line, as
  before. A gateway post (a run's or a task's result, a task waiting
  for a login) is the gateway's text already and is unchanged.
- **FR-020**: What an agent is told of a card MUST say that the gateway
  has already told the person, and that the agent mustn't describe,
  link to or repeat the card: `memory.show()`, `schedule.show()` and
  `browser.logins()` return `{"shown": true, "note": …}`
  (`relay::lines::SHOWN`), still nothing about memories, schedules or
  logins; `task.start`'s note and its description no longer ask the
  agent to tell its owner; an `approval_pending` reply's `waiting`
  says the gateway asked the person in its own words; a credential
  card's `next`, while the person hasn't answered, no longer asks the
  agent to point at the card. Every behaviour a note carries stays:
  saved, run the call again now; declined, don't ask again in this
  reply; approved, the gateway carries it out and the outcome comes
  under `notices`. The show methods' descriptions say "on your reply",
  never "under".
- **FR-021**: The stub model's scripted reply for a call that put up a
  card (`task.start`, a site login that isn't stored, the show
  methods, a call waiting for approval) MUST be a short sentence as a
  model would write, never the raw tool result, a link or "below".

**Checks**

- **FR-014**: Every rule above MUST have a test, the negative ones
  included (constitution X).

### Key Entities

- **Card look**: the frame rule, the base style, the buttons and the
  shell every card uses (`pages/card.rs`).
- **Schedules page grant**: unchanged (`Page::Schedules`, 30 days); it
  opens the page and now the card.

## Success Criteria *(mandatory)*

- **SC-001**: No frame sesh adds to a chat holds a link.
- **SC-002**: A person pauses or cancels a schedule from its result in
  one or two taps, without leaving the chat.
- **SC-003**: The credential, Google and logins cards look exactly as
  before; the approval card, the memory card and the live view differ
  only in their buttons and headings taking the shared look.
- **SC-004**: Every card is usable at 358 pixels wide, with no sideways
  scrolling.
- **SC-005**: Every card of a reply stays on the screen, one under
  another in the order they came, while it streams and after.
- **SC-006**: No two messages in a row carry the same schedule's or
  task's card.
- **SC-007**: Every card a chat reply carries comes with at most one
  line, the gateway's, the same each time for its kind, with no word
  an agent wrote; and no agent is asked to describe a card.

## Assumptions

- **Out of scope**: the "Connect Google" line the relay writes into a
  reply stays a link (specs/033 FR-017: a tab opened from a card is
  sandboxed); the full pages `/schedules/{grant}` and
  `/memories/{grant}` keep working, though nothing in the chat links to
  them any more; the stub's scripted reply text, except for a call
  that put up a card (FR-021); what a grant allows,
  schedules' rules and who may frame a page.
- **The schedules grant keeps its 30 days**: a scheduled result is read
  long after it is posted, and the same grant already opened the same
  controls on the page (ADR 0040).
- **The memory card's buttons stay at least 36 pixels tall**
  (specs/031 SC-005), so they take the shared full-size classes, not
  `.sm`.
