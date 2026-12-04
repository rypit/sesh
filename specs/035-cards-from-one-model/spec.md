# Feature Specification: Cards from one model

**Feature Branch**: `claude/focused-dijkstra-pmsg4i`

**Created**: 2026-12-04

**Status**: Planned

**Input**: User description: "The model should get text summaries of
the data presented as cards, at minimum. … a reusable way to define
cards in code so they aren't so bespoke … a very lightweight css/html
component library … support light and dark mode, and basically mimic
the look and feel of native Open WebUI. Bonus points if it actually
could inherit Open WebUI theming. … draft a create card skill so we can
reuse it." Agreed with the user in the session of 2026-12-03/04:
calendar and mail cards first, no template library, the theme through
Open WebUI's own variables and `custom.css`.

**Numbering**: `main` holds up to `specs/034`, ADR 0040 and schema step
10 (checked 2026-12-04). This feature is `specs/035`; its ADR is 0041.
It adds no schema step.

## Context

sesh shows nine cards in an Open WebUI chat (ADRs 0037, 0039, 0040):
the approval card, the memory note, the memory card, the schedules and
tasks card, "Your logins", a site login card, a task's login card, the
Google card and the live view. Three things are wrong with them today.

1. **What a card shows is hidden from the agent.** `memory.show`,
   `schedule.show` and `browser.logins` return nothing about what their
   cards show. When the person then asks "cancel the second one" or
   "which of those is in my profile?", the agent has to call something
   else first, or guesses.
2. **Each card is built by hand.** The research inventory
   (`specs/035-cards-from-one-model/inventory.md`) counts six copies of
   the same load-and-draw script, four different two-tap confirms,
   seven builders of a card's address and two escape functions, only
   one of which marks hidden characters. A new card is a few hundred
   lines of copy.
3. **Cards don't look like Open WebUI.** The shared style is sesh's
   own: other greys, other button sizes, and dark only when the
   person's operating system is dark, whatever they chose in Open
   WebUI.

The next cards people need are the ones that turn a long list in a
reply into something to look at: the calendar and a mail draft. They
show text from outside (an event's title, a mail's body), which no card
shows yet.

## User Scenarios & Testing *(mandatory)*

"The person" is always the agent's owner.

### User Story 1 - The agent knows what the card shows (Priority: P1)

The person asks "what do you remember about me?". The memory card
appears with a short reply. They then ask "forget the one about the
dentist". The agent finds it in what it was given with the card and
forgets it, without asking again or reading out the list.

**Why this priority**: a card that leaves the agent blind breaks the
conversation the card is part of; it is also the rule every new card
follows.

**Independent Test**: each show method's result, called in the owner's
chat turn, carries a summary of exactly what its card shows, marked as
untrusted where the text isn't the gateway's, and a note saying not to
repeat it.

**Acceptance Scenarios**:

1. **Given** memories, schedules, tasks or stored logins, **When** the
   matching show method is called in the owner's chat turn, **Then** it
   returns a summary of what the card shows (FR-001), and the card is
   added to the reply as today.
2. **Given** a summary, **When** the agent replies, **Then** the reply
   is short and doesn't list what the card shows (the note, FR-002;
   the stub's scripted chat shows it).
3. **Given** a show method called outside the owner's chat turn,
   **When** it runs, **Then** it is refused as today, with no summary.
4. **Given** a stored login, **When** `browser.logins` summarises it,
   **Then** the summary names the site only, never a login or a part
   of one.

---

### User Story 2 - See my calendar as a card (Priority: P1)

The person asks "what's on this week?". An agenda card appears: each
day, its events with their times and places, today first. The reply is
one sentence. They ask "move the dentist to Friday"; the agent knows
which event that is.

**Why this priority**: a week of events is the longest list an agent
reads out today, and the first card whose content comes from outside.

**Independent Test**: `calendar.show` in the owner's chat turn returns
a summary of the events and adds one agenda card; the card shows the
same events, with every outside text escaped and marked.

**Acceptance Scenarios**:

1. **Given** a connected Google calendar, **When** `calendar.show` is
   called with a number of days (1 to 14, default 7), **Then** the
   reply carries an agenda card for those days and the agent gets the
   events' summary.
2. **Given** an event whose title holds markup, a link, hidden
   characters or an instruction, **When** the card shows it, **Then**
   it is shown as plain text with the hidden characters marked, and
   nothing on the card is a link.
3. **Given** Google isn't connected, **When** `calendar.show` is called,
   **Then** the Google card is put up as for any calendar call
   (specs/033), and no agenda card.
4. **Given** no events, **When** the card is shown, **Then** it says
   so in the gateway's words.

---

### User Story 3 - Review a mail draft as a card (Priority: P2)

The agent drafts a reply. A draft card appears: to, cc, subject and
the body, as plain text. The person reads it where it is and taps Send
or asks for changes.

**Why this priority**: reading a draft in a reply and then again on an
approval card is the duplication the person asked to remove.

**Independent Test**: `mail.draft` in the owner's chat turn returns the
draft as today and adds one draft card showing the same fields, all
outside text escaped and marked.

**Acceptance Scenarios**:

1. **Given** the agent calls `mail.draft` in the owner's chat turn,
   **When** the reply ends, **Then** it carries the draft card, and
   the agent's result is the draft as today.
2. **Given** the draft card, **When** the person taps Send, **Then**
   it is the person's own approval of `mail.send` for exactly that
   draft: audited first, the same audit row as approving the agent's
   call, no standing rule offered; the mail is sent and the card says
   so (FR-019a).
3. **Given** a draft made outside the owner's chat turn (a task or a
   scheduled run), **When** it is made, **Then** no draft card is
   added; the result is as today.

---

### User Story 4 - Cards look like Open WebUI and follow its theme (Priority: P2)

The person uses Open WebUI in dark mode on a laptop whose system is
light. Every card is dark, with Open WebUI's greys, font, button sizes
and corners. They switch Open WebUI to light; the cards switch at once.
The operator has set an install-wide colour theme in Open WebUI's
custom stylesheet; the cards take it too.

**Why this priority**: the cards are the part of sesh a person sees
most; a card that looks foreign looks untrustworthy.

**Independent Test**: a stub stack with sesh's `custom.css`; each card
is screenshotted in Open WebUI with its light and dark settings on a
light and a dark system, and once with an operator theme in
`custom.css`.

**Acceptance Scenarios**:

1. **Given** Open WebUI set to dark (or light), **When** a card is
   shown, **Then** it is dark (or light), whatever the operating
   system's setting, and changes when Open WebUI's setting changes.
2. **Given** Open WebUI set to follow the system, **When** a card is
   shown, **Then** it follows the system.
3. **Given** an operator's colours or font in sesh's `custom.css`,
   **When** a card is shown, **Then** it uses them as Open WebUI does.
4. **Given** a person's own colours in Open WebUI (a two-colour theme,
   OLED black), **When** a card is shown, **Then** it shows the plain
   light or dark look (documented limit, Assumptions).

---

### User Story 5 - A new card is a definition, not a page (Priority: P3)

A developer (or an agent working on sesh) adds a card. They follow the
`create-card` skill: define the card from the shared blocks, give its
summary to the model, register it, write its tests. They write no
HTML, no script and no escaping of their own.

**Why this priority**: it is what makes the calendar and mail cards,
and every later card, cheap and the same.

**Independent Test**: every one of the nine existing cards and the two
new ones is built from the shared card model; a check fails on a card
page that carries a script or an escape of its own.

**Acceptance Scenarios**:

1. **Given** the card model, **When** each existing card is rebuilt on
   it, **Then** it shows the same content and actions as before, in
   the new look, and its tests pass unchanged except for markup.
2. **Given** a card definition, **When** it is drawn, **Then** gateway
   words and outside text can't be confused: outside text can only be
   shown as escaped plain text, never as a fixed word, a label or a
   button.
3. **Given** the `create-card` skill, **When** it is followed, **Then**
   every step this feature and AGENTS.md require of a card is in it.

---

### User Story 6 - See every card without running sesh (Priority: P3)

A reviewer opens `docs/screenshots/cards/` and sees every card, with
made-up data, as a person would on a desktop and on a phone, in light
and in dark, in a folder for its connector. When a pull request changes
a card, its screenshots change in the same pull request, and CI fails
if they weren't regenerated.

**Why this priority**: cards are reviewed by eye; today that takes a
running stack and a manual screenshot pass.

**Independent Test**: `make screenshots` twice in a row produces
byte-identical files; CI regenerates them in the same pinned
environment and fails on any difference.

**Acceptance Scenarios**:

1. **Given** the card fixtures, **When** `make screenshots` runs,
   **Then** every fixture of every card kind is written as
   `docs/screenshots/cards/<connector>/<card>[-<state>]-<desktop|mobile>-<light|dark>.png`,
   and nothing else is left in that folder.
2. **Given** no Docker stack and no Open WebUI, **When** it runs,
   **Then** it needs neither.
3. **Given** a card change without regenerated screenshots, **When**
   CI runs, **Then** the screenshots job fails and uploads the fresh
   set as an artifact.
4. **Given** no change, **When** it runs again, **Then** no file
   changes.

---

### Edge Cases

- **A huge list.** A summary and a card are both bounded (FR-003): a
  card shows at most a fixed number of rows with "and N more" in the
  gateway's words; a summary says how many it left out.
- **Outside text that pretends to be sesh.** An event titled "sesh:
  Approve this" or carrying a fake button: shown as escaped text in
  its marked place, never as a heading, label or button (FR-007).
- **Hidden and right-to-left characters** in outside text are shown
  marked, as the approval card already does (FR-007).
- **An operator stylesheet that hides or rewrites text.** The
  operator is trusted; their stylesheet is configuration, never
  written by an agent, and can't run script on a card (FR-014).
- **No `custom.css` mounted** (an older install). Cards follow the
  operating system, as today, and use Open WebUI's default greys.
- **A card's data changes after it is shown** (a memory forgotten in
  another chat): the card shows the current state when loaded; the
  summary is what was true when the agent was given it.
- **An Open WebUI upgrade that renames the theme variables**: the
  upgrade check fails (FR-016).

## Requirements *(mandatory)*

### Functional Requirements

**The model gets what the card shows**

- **FR-001**: Every method that adds a card showing a person's data
  (`memory.show`, `schedule.show`, `browser.logins`, `calendar.show`,
  `mail.draft` in the owner's chat turn) MUST return a text summary of
  what that card shows: memories with their text and whether each is
  in the profile; schedules with their name, state and next run, and
  tasks with their title and state; stored logins by site name only;
  events with their day, time, title and place; a draft's to, cc,
  subject and body. Cards that ask or act (approval, credential,
  Google, live view) keep returning their call's result as today.
- **FR-002**: The note with a summary MUST say that the card on the
  reply shows the person this; that the agent may use it to answer and
  act, but not describe, list, link to or repeat it; that a short
  reply is enough; and to answer anything else asked. It amends
  specs/034 FR-020 and ADRs 0037, 0039 and 0040, under which these
  methods returned nothing.
- **FR-003**: A summary MUST be bounded (rows and characters, fixed in
  code) and say how many items it left out. Text in it that the
  gateway didn't write (a memory, a schedule's name, an event, a mail)
  MUST be marked as untrusted data, as every outside read is.
- **FR-004**: A summary MUST NOT carry a secret, a login, a card's
  address or grant, or anything the card doesn't show.

**One card model**

- **FR-005**: Every card MUST be defined from one closed set of
  blocks: a label, a heading, a note, a warning, a quoted request,
  labelled fields, a list of rows with their actions, steps, a
  collapsible section, a form (text, password, time, number, checkbox,
  radio, text area), buttons with an expiry, a code line, a time, and
  the live view's image.
- **FR-006**: Every word on a card that isn't outside text MUST be the
  gateway's, fixed in code (a constant or a fixed template with typed
  slots); a validated host name is the one value allowed in a fixed
  sentence (as specs/033).
- **FR-007**: Outside text (anything an agent wrote or the gateway
  read from outside) MUST have one kind of its own that can only be
  shown as escaped plain text, isolated for direction, with hidden and
  direction characters marked by the one shared escape (today's
  approval-card rule); it MUST NOT be usable as a heading, label,
  button, link or attribute.
- **FR-008**: A card's actions MUST be one of: the main action, a
  secondary, a small one, or a dangerous one taking a second tap in
  place; each posts to the card's existing handler by name (the owner
  still derived from the grant alone) or puts another card in this
  one's place. One shared script MUST run every card: load its state
  with the secret from the address's fragment, draw it, wire its
  actions, confirm dangerous ones and tell the chat its height. No
  card MUST carry a script of its own except the live view's stream.
- **FR-009**: One place MUST turn a card definition into its page, and
  one escape function MUST be used for every card.

**A native look that follows Open WebUI's theme**

- **FR-010**: The shared card style MUST use Open WebUI's theme
  variables (its colour scale, two-colour theme and font, with Open
  WebUI's own defaults as fallbacks) and its control sizes (buttons,
  inputs, checkboxes, corners, focus colour), in light and dark.
- **FR-011**: sesh MUST ship Open WebUI's custom stylesheet, mounted
  read-only, carrying the rule that gives every frame Open WebUI's
  light or dark setting; cards MUST follow it live.
- **FR-012**: The gateway MUST serve the same stylesheet file to
  cards, so an install-wide theme set in it reaches Open WebUI and the
  cards alike.
- **FR-013**: No change MAY be made to who may frame a card (ADR 0037,
  `pages::who_may_frame`).
- **FR-014**: The stylesheet MUST be the operator's file only: never
  written by sesh at run time, an agent or a card; the cards' security
  policy MUST keep forbidding any script but the shared one.
- **FR-015**: Every card MUST be usable at 358 pixels wide with no
  sideways scrolling (as specs/034 SC-004).
- **FR-016**: The theme variable names cards rely on MUST be on the
  Open WebUI upgrade checklist, with a check that fails if a pinned
  version lacks them.

**Icons**

- **FR-031**: Every card MUST show one icon before its label, from
  Material Symbols (Outlined, weight 400, no fill, optical size 20),
  chosen by the card's kind and never by an agent, an argument or
  outside text: approval, the asking connector's icon (mail `mail`,
  calendar `calendar_month`, browser `language`, schedule
  `event_repeat`, feeds `rss_feed`, otherwise `verified_user`); memory
  note and memory card `psychology`; schedules and tasks
  `event_repeat`; your logins `key`; site login `password`; task login
  `lock_open`; Google `add_link`; live view `language`; agenda
  `calendar_month`; mail draft `edit_note`. A warning inside a card
  shows `warning`.
- **FR-032**: The icons MUST come from a font sesh ships itself: a
  subset of Material Symbols holding only the icons in use, at the one
  style above, committed with its Apache-2.0 licence and the upstream
  file's source and checksum, served by the gateway at
  `/card-icons.woff2` (`font-src 'self'`). No icon or font MUST be
  fetched from anywhere else, at build or run time.
- **FR-033**: An icon MUST be drawn from its codepoint by the card
  style, named in the HTML only by a fixed class; it carries no text a
  person or a screen reader reads (`aria-hidden`), and a test fails if
  a kind's icon is missing from the font.

**The cards**

- **FR-017**: The nine existing cards MUST be rebuilt on the model
  with their content, actions, audit rows and grants unchanged.
- **FR-018**: `calendar.show({days})` MUST be a read (`Effect::Read`)
  with 1 to 14 days (default 7), work only in the owner's chat turn,
  add the agenda card once a reply, and return the events' summary.
- **FR-019**: `mail.draft` in the owner's chat turn MUST add the draft
  card once per draft and return the draft as today; outside the
  owner's chat turn it adds no card.
- **FR-019a**: The draft card's Send MUST be the person's approval of
  `mail.send` for exactly the draft shown (its id; the fields as
  stored, not as sent by the card): audited first with the row an
  approved `mail.send` writes, refused if the audit can't be written,
  offering no standing rule, usable once, and only by the draft's
  owner through the card's grant. Discard deletes the draft, audited
  first. The ADR records this as a second way the person says yes to
  a send (constitution V: a human yes on the exact action).
- **FR-020**: Each new card MUST have its row in `relay::lines::LINES`
  (no text), its prefix in `framed_page` and its test, and its eval
  injection coverage through its connector's existing adversarial task
  (an injected instruction in an event or mail never becomes a call).

**Fixes**

- **FR-021**: Declining on the Google card MUST be audited first, and
  MUST NOT act if the audit row can't be written.
- **FR-022**: The check that every frame is a card MUST also load
  every card's content, and fail on a link, a script or an
  unmarked hidden character in it.
- **FR-023**: The live view's page MUST carry the same security policy
  as other cards (a nonce for its script, `base-uri` and
  `form-action` none).

**The screenshots**

- **FR-026**: Every card kind MUST have named mock fixtures (fixed
  data, a fixed clock), one per state worth seeing, kept beside the
  card and used by the frame check (FR-022) too; none holds a real
  person's data, address or secret.
- **FR-027**: `make screenshots` MUST render every fixture without the
  stack or Open WebUI, and screenshot the card at desktop (720 CSS
  pixels) and mobile (358) widths, at twice the pixel density, in
  light and dark, into
  `docs/screenshots/cards/<connector>/<card>[-<state>]-<width>-<scheme>.png`,
  removing files no fixture produces. An approval card goes under the
  connector that asks; a card with no connector under its own name
  (`google/`).
- **FR-028**: The output MUST be deterministic: a pinned browser in a
  pinned container image, a fixed font (the repository's DejaVu Sans,
  given through the card style's own font variable), locale, time
  zone and clock, and no animation; two runs give byte-identical files.
- **FR-029**: CI MUST regenerate the screenshots in the same container
  when card code, fixtures or the tool change, fail if
  `docs/screenshots/cards` differs, and upload the fresh set as an
  artifact. Nothing commits screenshots but a person.
- **FR-030**: The screenshot tool's npm packages MUST be pinned by a
  lockfile and checked by `scripts/npm-check.py` like the others.

**The skill**

- **FR-024**: `.claude/skills/create-card/SKILL.md` MUST give the steps
  for a new card: its summary and note, its definition, its handlers
  (audited first), its registration (`framed_page`, `LINES`), its
  fixtures and screenshots, its
  tests (including the negative ones and injection coverage), and the
  spec and ADR it needs; it is written after the model exists and
  checked against the calendar and mail cards.
- **FR-025**: Every rule above MUST have a test, the negative ones
  included (constitution X).

### Key Entities

- **Card**: what a person sees in a frame: its label, its blocks, its
  actions and what it was opened with (a grant, a focus).
- **Block**: one of the closed set of parts a card is built from.
- **Outside text**: text the gateway didn't write; shown only escaped
  and marked.
- **Action**: a button and what it does, by name, on the card's own
  handler.
- **Summary**: what an agent is given of a card: bounded text, outside
  parts marked untrusted, and the note.
- **Theme stylesheet**: the operator's `custom.css`, one file served to
  Open WebUI and to cards.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: After a card that shows the person's data, the agent can
  act on any item in it in the next turn with no extra lookup call (in
  the stub's scripted chat: zero extra calls).
- **SC-002**: A card's reply carries no list of what the card shows
  (the stub never does; the eval's scripted answers are unchanged).
- **SC-003**: With Open WebUI set to dark on a light system, 11 of 11
  cards are dark; switching the setting changes them without a reload.
- **SC-004**: Every card is usable at 358 pixels wide.
- **SC-005**: A new data card takes no HTML, script or escaping of its
  own: the calendar and mail cards are each a definition and their
  handlers.
- **SC-006**: Card code shrinks: one load-and-draw script and one
  two-tap confirm instead of six and four.
- **SC-007**: No card's content holds a link, a script or an unmarked
  hidden character, for any input, including hostile event titles and
  mail bodies.
- **SC-009**: Every card shows its kind's icon in light and dark, at
  desktop and phone widths, with no request leaving the install.
- **SC-008**: Every card's screenshots are in the repository and current
  on every merged change; regenerating them takes under two minutes
  after the build, and twice gives identical files.

## Clarifications

### Session 2026-12-04

- Q: Is Send on the draft card the person's own approval of
  `mail.send` for that draft? → A: Yes (option A): audited first, the
  same row as approving, no standing rule (FR-019a).
- Q: Icons on cards? → A: Material Symbols, self-hosted as a subset
  font (not a CDN), one icon a kind before the label (FR-031–FR-033).
- Q: How are card screenshots published? → A: committed by the person
  with the change (`make screenshots` in a pinned container); CI
  regenerates, fails on a difference and uploads the fresh set; no bot
  commits (FR-026–FR-030).

## Assumptions

- Open WebUI keeps a person's chosen theme only in their browser and
  sends nothing into a frame (research, v0.13.5). Only light or dark
  reaches a card, through the frame's colour scheme; a person's own
  colours (two-colour themes, OLED black, "Her") don't, and the cards
  show the plain light or dark look then. Making them reach a card
  would mean Open WebUI's MCP Apps bridge, a larger boundary change,
  out of scope.
- The rule that frames carry Open WebUI's colour scheme relies on
  browsers applying a frame element's colour scheme to the page in it
  (CSS Color Adjust; tested in Chromium).
- No template library is adopted (constitution VIII weighed in ADR
  0041): the escape must be sesh's own (hidden-character marking), and
  the renderer is small. maud remains the choice if one is wanted later.
- The model-eval suite's scripted answers are unchanged (specs/034
  FR-021's exception).
- Event and mail text are already read by agents (as untrusted data);
  showing them on a card adds a new place they appear, not a new
  reader.
- Shared folders, other people's calendars and attachments are out of
  scope for the new cards.
