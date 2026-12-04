# Feature Specification: Memory cards in the chat

> **Amended by specs/035 (ADR 0041)**: `memory.show()` returns a summary of the memories the card shows (FR-008 no longer holds that it returns nothing about them); the memory card and the note are built from the one card model in `pages/card/` and follow Open WebUI's light or dark setting.

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-03

**Status**: Draft

**Input**: User description: "I want the memories cards, and I want to make sure that having them doesn't open up any security issues." Decided in conversation on 2026-12-03: sesh keeps its own memory store and Open WebUI's memory screen stays off; the person manages what their agent remembers on a sesh page shown in a frame inside the chat; each memory shows who changed it last, and a history of changes, with the agent's or the person's name kept out of the memory's text.

**Numbering**: `main` holds up to `specs/030`, ADR 0036 and schema step 8 (checked 2026-12-03, no open pull requests). This feature is `specs/031`; its ADR is 0037 and its schema step 9.

## Context

A person can already see and forget what their agent remembers, on a
page sesh opens in a new tab from a note under a reply (specs/024). Two
things are missing. The page can't be used where the person is, in the
chat; and it doesn't say who wrote a memory, the agent or the person,
or how it has changed.

Open WebUI has a memory screen of its own. It was looked at on a
running stack (research.md): it shows only each memory's text, it
records "manual" or "tool" for the last change and nothing more, it
can't name an agent, and it keeps no history. sesh's own page, shown in
a frame in the chat, does all of it, with no data moved and no wider
key. So Open WebUI's memory stays off and this feature builds on
sesh's.

A frame in the chat is a new place for a page with buttons on it. The
same check found two ways for something not hosted by sesh to appear
in an Open WebUI chat. Both exist today, apart from this feature, and
both are closed here first, so that the cards arrive on firmer ground
than there is now.

This feature has two parts, each its own pull request:

1. **The chat shows only sesh's frames, and only the chat shows them.**
   Hardening, with nothing new to see.
2. **The cards.** The memories page in a frame, sized to fit, with
   editing and a history.

## User Scenarios & Testing *(mandatory)*

"The person" is always the agent's owner.

### User Story 1 - See and manage what my agent remembers, in the chat (Priority: P1)

The person asks "what do you remember about me?" Under the reply a card
appears: each memory with Edit and Forget, which ones are in their
profile, and who last changed each. They correct one and forget
another without leaving the chat.

**Why this priority**: it is the feature.

**Independent Test**: in the stack, a chat turn that asks for the
memories gets a reply carrying the gateway's frame; the frame lists the
owner's memories; an edit and a forget made in it change what the
agent recalls on the next turn.

**Acceptance Scenarios**:

1. **Given** a person with memories, **When** they ask their agent to
   show them, **Then** the reply carries a frame the gateway added,
   listing their memories and nobody else's.
2. **Given** the card, **When** the person edits a memory, **Then** the
   new text is what the agent recalls, and the card shows "you edited
   this".
3. **Given** the card, **When** the person forgets a memory, **Then**
   it is gone from the card, from recall and from the index.
4. **Given** the card on a phone-width screen, **When** it is shown,
   **Then** it fits the message's width with no sideways scrolling and
   the frame is as tall as its content.
5. **Given** memories changed during a turn, **When** the reply ends,
   **Then** the note under it opens the same card.

### User Story 2 - Know who wrote what (Priority: P1)

Each memory says who changed it last and when: "max added this",
"you edited this", "max updated this in the scheduled run Weekly
brief". Opening its history shows each change in order. None of this
is in the memory's text, and none of it reaches the model.

**Why this priority**: a memory the person didn't write is the one
they most need to notice.

**Independent Test**: an agent saves a memory in a chat, the person
edits it on the card, and an agent updates it in a scheduled run; the
history holds three entries naming, in order, the agent, the person and
the agent with the run; `memory.recall` returns only the text.

**Acceptance Scenarios**:

1. **Given** an agent saves a memory, **When** the card is shown,
   **Then** it names that agent by its display name and the time.
2. **Given** the person edits a memory on the card, **When** the card
   is shown again, **Then** the latest entry says the person did.
3. **Given** a change made in a scheduled run or a long task, **When**
   its history is opened, **Then** the entry says which.
4. **Given** any memory, **When** an agent recalls it or reads the
   profile, **Then** it gets the text alone: no name, no history.
5. **Given** a memory is forgotten, **When** anything is looked up
   afterwards, **Then** its history is gone with it.

### User Story 3 - Nothing but sesh's frames in the chat (Priority: P1)

A reply can't put a frame in the chat, whatever it contains. A page
previewed from a reply can't send anything anywhere. sesh's own framed
pages can be framed only by the household's Open WebUI.

**Why this priority**: it is the condition the feature was asked for
under, and two of the gaps exist today.

**Independent Test**: in the stack, with a browser: a reply naming a
frame at Open WebUI's own address, at an outside address, and with
inline HTML shows no frame; a previewed HTML block whose script tries
to send a request out is refused by the browser; sesh's card and its
memory frame, loaded in a frame on another origin, are refused.

**Acceptance Scenarios**:

1. **Given** a reply whose text holds a frame pointing at an HTML file
   in Open WebUI, **When** it is shown, **Then** no frame loads.
2. **Given** a reply with an HTML code block, **When** the person
   previews it, **Then** its script can't make a request to any
   address.
3. **Given** one of sesh's framed pages, **When** a page on any origin
   but the household's Open WebUI frames it, **Then** the browser
   refuses.
4. **Given** the runtime sends a frame of its own in a reply, **When**
   the relay passes the reply on, **Then** it is dropped, as now.
5. **Given** the memory card's address, **When** its grant has expired
   or belongs to another person, **Then** the frame shows only that the
   link has expired.

### Edge Cases

- **No memories**: the card says so, and offers nothing to edit.
- **An agent with no `memory` connector**: asked to show memories, it
  can't, and no card is added.
- **A memory edited to the same text as another**: the existing
  duplicate rule applies; the card says which was kept.
- **A memory past the length limit**: the edit is refused in plain
  words and nothing changes.
- **Two cards open in two chats**: each shows the store as it is when
  loaded; an action on one is seen on the other at its next load.
- **Open WebUI's own theme**: the card follows the device's light or
  dark setting; it can't see Open WebUI's.
- **A scheduled run or a task**: it can't open a card; nobody is there.
- **Memories from before this feature**: they have no history; the
  card shows when they were last updated and by which agent, which the
  store already holds.

## Requirements *(mandatory)*

### Functional Requirements

**The frames (US3)**

- **FR-001**: Open WebUI's content policy MUST allow frames from
  sesh's approvals address only, not from Open WebUI's own address,
  and `sesh doctor` MUST check it.
- **FR-002**: Open WebUI's content policy MUST refuse a script's
  requests to any address but Open WebUI's own, so a previewed page
  can send nothing out.
- **FR-003**: Every page sesh serves for framing MUST name the
  household's Open WebUI as the only site that may frame it. Every
  other sesh page MUST refuse framing, as now.
- **FR-004**: Only the gateway MUST be able to add a frame to a reply
  or a post (unchanged; restated because the cards depend on it).

**The card (US1)**

- **FR-005**: The gateway MUST serve the person's memories as a page
  meant for a frame: opened by a grant bound to that person and that
  page, short-lived, with its secret in the address fragment; using no
  cookie and no stored state.
- **FR-006**: The card MUST list the person's memories with, for each,
  its text, whether it is in the profile, and who changed it last and
  when; and MUST let the person edit its text, forget it, and put it
  in or take it out of the profile, within the store's existing limits.
- **FR-007**: The card MUST tell the chat page its height, so the frame
  fits it, and MUST act on nothing the chat page sends it.
- **FR-008**: An agent MUST be able to ask for the card to be shown
  (`memory.show()`): a read, which returns nothing about the memories
  and makes the gateway add the frame to that turn's reply. It MUST
  work only in the owner's chat turn.
- **FR-009**: The note under a reply in which memories changed MUST
  open the card in place.

**Who changed what (US2)**

- **FR-010**: Every change to a memory (added, updated, edited,
  profile set or cleared) MUST be recorded with who made it (an agent,
  by id, or the person), when, and where (a chat, a scheduled run by
  name, a task by title, or the card). The record MUST NOT hold the
  memory's text, before or after.
- **FR-011**: The card MUST show each memory's changes, newest last,
  naming an agent by its display name.
- **FR-012**: No history and no name of who changed a memory MUST
  reach a model: `memory.recall`, `memory.profile` and the block
  before a turn carry the text alone.
- **FR-013**: Forgetting a memory MUST remove its history. Removing a
  person's memories MUST remove all of it.

**Records and safety**

- **FR-014**: A change made on the card MUST be audited before it is
  made, as the person's, with no memory text.
- **FR-015**: Memory text shown on the card MUST be shown as text:
  nothing in it is ever markup, a link or an instruction.
- **FR-016**: Every rule above MUST have a test, including the
  negative ones (constitution X): another person's grant, an expired
  one, a frame on another origin, a frame from a reply, a previewed
  script's request.

### Key Entities

- **Memory change**: one entry in a memory's history: the memory, the
  kind of change, who (agent id or the person), when, and where. No
  text.
- **Card grant**: an existing page grant, bound to the memories card.

## Success Criteria *(mandatory)*

- **SC-001**: A person corrects a wrong memory in under 15 seconds from
  reading it, without leaving the chat.
- **SC-002**: For every memory an agent wrote, the card says so, and
  for every one the person wrote or edited, it says that: no entry is
  unattributed among memories changed after this feature.
- **SC-003**: No frame appears in a chat that the gateway didn't add,
  in every case the tests try.
- **SC-004**: No request leaves the browser from a previewed reply.
- **SC-005**: The card is usable at 358 pixels wide: no sideways
  scrolling, every control at least 36 pixels tall.
- **SC-006**: Nothing about who changed a memory appears in any
  request to a model.

## Assumptions

- **The history holds no memory text.** It says that a memory changed
  and who changed it, not what it said before. Keeping old text would
  mean sesh holds on to what a person corrected. (Decided here as the
  safer default; say if earlier versions are wanted.)
- **The history lives as long as its memory**, and no longer.
- **A card's grant lasts an hour.** The note's link today lasts a day;
  a page with buttons, shown in the chat, gets less.
- **The person is told nothing new by a notification.** The card
  appears only when asked for, or from the note.
- **Open WebUI's memory feature stays pinned off.**
- **Docker, the browser and Open WebUI enforce the content policy.** A
  browser that ignores it isn't protected; that is the footing the
  approval card already stands on.
