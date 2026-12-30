# Feature Specification: Each browser session has its own card, and ends

**Feature Branch**: `claude/project-thread-8p7z7j`

**Created**: 2026-12-30

**Status**: Draft

**Input**: The owner, after a test of sesh's own chat app, 2026-12-30
6:10 PM ET: "After a test, we browser could use some Improvements. For
example, in one chat I used the browser a few times, and all the browser
cards seemed to be tied to the active, latest card. I’d like for
sessions to be able to be stopped and restarted, and older sessions
should just show wherever the browser was at the time of competing its
browser session." Then, 6:11 PM ET, in this spec's thread: "Also we
should figure out how to support multiple concurrent sessions for a
user".

What happens today, on main after spec 124: an agent has one browser,
which is always on and holds one page. The first time the agent uses it
in a turn (or in a background run), the chat gets a browser card: a
small live picture of the browser, a line that says who is driving, and
"Open" for the larger window where the person can watch closely or take
over. That card is not tied to anything that ends. It is a window onto
the agent's one browser as it is this second, and it is made anew each
time the chat is opened. So:

- *Every card follows the newest one.* A chat where the agent used the
  browser in three turns shows three cards, and all three show the same
  picture: whatever the browser is doing now, even when that is work
  for another chat. This is what the owner saw.
- *Nothing ends.* When the turn is over the card still says "Live:
  Robin is at work", until its live view runs out and it says "Live
  view ended" with whatever picture it last had, or none after the page
  is opened again. sesh keeps no picture and no record of where the
  browser was when a piece of work finished.
- *Nothing can be stopped or started again.* The person can take over,
  but can't end the agent's use of the browser from the card, and has
  no way back to where an earlier piece of work left off.
- *One at a time.* The agent's background runs share the one page: the
  run that last used it keeps it while it is in progress and another
  run's call waits, then fails with "Another of your runs is using this
  session right now". A chat finds the page wherever the last chat or
  run left it.

What this spec holds: a browser session is one piece of work's use of
the browser, with a start and an end; each has a card of its own that
shows only that session; an ended session's card shows where the
browser was when it ended; the person can stop a session from its card
and start it again from where it stopped; and [NEEDS CLARIFICATION:
several sessions at once, for one agent: in this spec, in the spec
right after it, or by another design. Asked of the owner 2026-12-30;
User Story 4 is written for the suggested answer, a page of its own for
each chat and each background run in the agent's one browser.]

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Each card shows its own session, and an ended one shows where it ended (Priority: P1)

Sam asks her agent to find the library's opening hours. It opens the
library's site, and a browser card appears in the chat, live while the
agent works. The agent answers and the turn ends. The card now shows
the library's page as it was at that moment, with a line saying the
session ended, when, and on which site. Later in the same chat Sam asks
for a train time. A second card appears, live, on the rail site. The
first card doesn't move: it still shows the library's page. When Sam
opens the chat the next morning, both cards show where each session
ended.

**Why this priority**: it is the fault the owner reported. A card that
shows another piece of work's browser is wrong, and can show one chat
what a different chat is doing.

**Independent Test**: in one chat, have the agent use the browser in
two turns on two different sites; after both turns, open the chat
again: the first card shows the first site's last picture and site
name, the second card the second's, and neither is live.

**Acceptance Scenarios**:

1. **Given** a chat where the agent used the browser in an earlier
   turn, **When** the agent uses the browser again in a later turn,
   **Then** the earlier card's picture, site and words don't change,
   and a new card shows the new session.
2. **Given** a session whose turn is in progress, **When** the turn
   ends, **Then** its card stops being live without the person doing
   anything, and shows the last picture, the site the browser was on
   and when the session ended.
3. **Given** an ended session's card, **When** the person opens the
   chat again on another day or another device, **Then** the card shows
   the same picture, site and time.
4. **Given** two chats with the same agent, each with a browser card,
   **When** the agent uses the browser in one, **Then** no card in the
   other chat changes.
5. **Given** a background run that used the browser, **When** its
   result is posted to the chat, **Then** the result's browser card
   shows where that run's session ended, not what the browser is doing
   now.
6. **Given** a session that ended before any picture came, **When** its
   card is shown, **Then** it says the session ended and when, with no
   picture and no broken image.
7. **Given** an ended session's card, **When** another person signed in
   to the same install opens any page, **Then** they can't see that
   card, its picture or its site.

---

### User Story 2 - The person can stop a session from its card (Priority: P2)

Sam watches her agent click through a shop's pages and decides she
doesn't want it to go on. She presses "Stop" on the card. The card
shows where the browser was and says she stopped the session. The page
the agent had open is closed. The agent is told its owner stopped the
browser session, tells her so, and doesn't use the browser again in
that turn.

**Why this priority**: "I’d like for sessions to be able to be stopped".
Today the only way to halt the browser is to take over or to stop the
whole reply.

**Independent Test**: while a turn uses the browser, press "Stop" on
its card: the card shows the last picture as ended by the person, the
agent's next browser call in that turn is refused in sesh's own words,
and the browser no longer shows the page.

**Acceptance Scenarios**:

1. **Given** a live session's card, **When** the person presses "Stop",
   **Then** the session ends: the card shows the last picture and site
   and says the person stopped it.
2. **Given** a session the person stopped, **When** the agent calls the
   browser again in the same turn or run, **Then** the call is refused
   and the agent is told its owner stopped the browser session; no new
   card appears.
3. **Given** a session the person stopped, **When** the person sends
   the agent a new message that needs the browser, **Then** the agent
   may use it, as a new session with a new card.
4. **Given** a stopped session, **When** anyone looks at the agent's
   browser, **Then** the page that session had open is no longer
   open.
5. **Given** the person has taken over in the larger window, **When**
   they press "Stop" there or on the card, **Then** control is handed
   back first, as it is today, and then the session ends.
6. **Given** a "Stop" press, **When** the audit log is read, **Then**
   it holds a row for it as the person's act, written before the
   session was ended.

---

### User Story 3 - The person can start an ended session again (Priority: P2)

Sam's agent got as far as a sign-in page and the turn ended. An hour
later she opens the chat. The card shows the sign-in page as it was.
She presses "Start again": the browser opens that page again and the
card is live. She opens the larger window, takes over, signs in, hands
back and tells the agent to go on. The agent's next turn gets a card of
its own, and the card she started again shows where she left it.

**Why this priority**: "stopped and restarted". An ended card would
otherwise be a dead end: the person couldn't get back into the browser
between turns, which they can today.

**Independent Test**: end a session on a known page; press "Start
again" on its card: the card is live and shows that page's address
loaded again; open the larger window and take over; press "Stop": the
card shows the new last picture.

**Acceptance Scenarios**:

1. **Given** an ended session's card whose last site is known,
   **When** the person presses "Start again", **Then** the browser
   opens the address the session ended on and the card is live again.
2. **Given** a session started again, **When** the person opens the
   larger window, **Then** they can watch and take over exactly as
   with any live session.
3. **Given** a session started again with nobody watching it, **When**
   ten minutes pass, **Then** it ends on its own and its card shows
   where it was.
4. **Given** a session started again in a chat, **When** the agent
   next uses the browser, **Then** that is a new session with a new
   card, and the one started again ends and shows where the person
   left it.
5. **Given** an ended session whose last address the person may no
   longer go to (the site check or the outbound check refuses it),
   **When** they press "Start again", **Then** the card says in sesh's
   words that the page can't be opened, and nothing is opened.
6. **Given** an agent whose browser is in use by another session,
   **When** the person presses "Start again" on an older card,
   **Then** the card says the browser is in use and by what (a chat or
   a background run, by its name), and the live session is not
   disturbed.
7. **Given** a session that ended with no site (it never opened a
   page), **When** its card is shown, **Then** it offers no "Start
   again".
8. **Given** a "Start again" press, **When** the audit log is read,
   **Then** it holds a row for it as the person's act, naming the site
   only as a count, as a takeover's going somewhere is counted.

---

### User Story 4 - Several sessions at once (Priority: P3)

Sam has a chat open where her agent is half way through a shop's
checkout, waiting for her. Her morning job starts and reads three news
sites in the browser. The checkout page is untouched: the job has a
page of its own. In another chat she asks the agent to look up a
recipe; it does, on a third page, and when she goes back to the first
chat and says "go on", the agent finds the checkout exactly where it
was. Each chat's card shows its own page. She signed in to the shop
once, and every page is signed in.

**Why this priority**: "we should figure out how to support multiple
concurrent sessions for a user". It is the larger change, and the
first three stories are right without it.

**Independent Test**: leave a chat's session on one page; run a
background job that uses the browser on another site while it is
there; then ask the first chat's agent for a snapshot: it is still on
the first page, and each card showed only its own page throughout.

**Acceptance Scenarios**:

1. **Given** a chat whose last session ended on a page, **When**
   another chat or a background run uses the browser, **Then** the
   first chat's page is not moved, and the agent's next browser call
   in the first chat finds it as it was.
2. **Given** two background runs of one agent that both use the
   browser, **When** they run at the same time, **Then** neither waits
   for the other and neither sees the other's page.
3. **Given** the person is signed in to a site in one session,
   **When** another session of the same agent opens that site,
   **Then** it is signed in too.
4. **Given** an agent already has as many pages open as the install
   allows, **When** one more piece of work needs the browser, **Then**
   the page that has gone longest unused and has no session live is
   closed to make room, and that chat's next session opens its last
   address again.
5. **Given** a session in one chat, **When** the person takes over
   there, **Then** only that session's calls wait; the agent's other
   sessions go on.
6. **Given** any rule that holds for the agent's browser today (a new
   site asks first, a page goes only where its chat opened, a send is
   held), **When** several pages are open, **Then** the rule holds for
   each page on its own, by its own chat's or run's sites.

---

### Edge Cases

- The gateway restarts while a session is live: the session is ended
  as "ended when sesh restarted", with the last picture sesh had kept,
  or none.
- The browser itself stops or its connection drops mid-session: the
  session ends the same way, and the agent's call fails as it does
  today.
- The turn is stopped by the person in the chat (not on the card), or
  fails: the session ends as when a turn ends.
- A session ends while the person is in control in the larger window:
  control is handed back, the window says the session has ended, and
  the card shows the last picture.
- The last picture shows something private (an account page). It is
  the person's own, kept only for them, shown only on their own card,
  and gone when they delete the chat.
- The page's address holds outside text of any length or shape: the
  card shows only the site's name, checked as a host name, never the
  whole address.
- An ended card's picture is past the limit sesh keeps for a person:
  the card says when and where the session ended, with no picture.
- "Stop" is pressed twice, or pressed on a card whose session has just
  ended on its own: the second press changes nothing and the card
  shows the ended session.
- "Start again" is pressed on two cards of the same agent at nearly
  the same moment: one starts; the other is told the browser is in
  use.
- A person who is not the agent's owner, or an agent removed since:
  the card says it has ended and shows nothing.

## Requirements *(mandatory)*

### Functional Requirements

**A session**

- **FR-001**: sesh MUST treat an agent's use of its browser for one
  piece of work as one browser session: it starts with the first
  browser call of a chat turn or of a background run, and belongs to
  that turn or run, to its chat, to the agent and to the agent's
  owner.
- **FR-002**: A session MUST end when its turn or run ends, however
  that happens (finished, failed, stopped in the chat, timed out),
  when the person stops it (FR-012), when the gateway restarts, or
  when the browser can no longer be reached.
- **FR-003**: When a session ends, sesh MUST keep, for its owner
  alone: the last picture of its page, the site its page was on (a
  host name), the address to start it again from, when it ended, and
  why (its work finished, the person stopped it, nobody was watching,
  sesh restarted, the browser was lost).
- **FR-004**: The picture and the address are outside content: sesh
  MUST show the picture only as a picture and the site only as a
  checked host name, MUST NOT give either to an agent, and MUST NOT
  write the address to the audit log, a log line or a card.
- **FR-005**: sesh MUST keep an ended session's picture for as long as
  its chat is kept, up to a limit of pictures a person (the oldest
  going first), and MUST remove it when its chat is deleted. Past the
  limit the session's other facts remain.

**Its card**

- **FR-006**: Each session MUST have exactly one card, shown with the
  turn (or the background run's result) that started it, and that card
  MUST show only that session: never another session's picture, site
  or state, of the same chat or any other.
- **FR-007**: While a session is live its card MUST show what it shows
  today (the live picture, who is driving, "Open" for the larger
  window) and "Stop".
- **FR-008**: When a session ends its card MUST change, without the
  person reloading anything, to the ended session: the kept picture,
  the site, when it ended and why in one line, and "Start again" where
  FR-014 allows it.
- **FR-009**: An ended session's card MUST show the same thing each
  time the chat is opened, on any device the person is signed in on.
- **FR-010**: The card MUST fit on one phone screen in every state,
  use the card model's blocks and style with no image background, and
  put no outside text in a label, a button, an attribute or a link.
- **FR-011**: Only the session's owner MUST be able to open its card,
  its picture or its larger window; every route to them MUST refuse
  another person as every card's routes do.

**Stopping**

- **FR-012**: The person MUST be able to stop a live session from its
  card and from the larger window. A stop MUST be audited as the
  person's act before the session is ended, MUST hand control back
  first if the person had it, and MUST close the page the session had
  open.
- **FR-013**: After the person stops a session, the agent's browser
  calls in that same turn or run MUST be refused in sesh's own words
  ("Your owner stopped this browser session"), and MUST NOT start a
  new session. A later turn or run MAY use the browser, as a new
  session.

**Starting again**

- **FR-014**: The person MUST be able to start an ended session again
  from its card when it ended on a site and its agent is still theirs.
  Starting again MUST open the kept address in the agent's browser, as
  an address the person typed in a takeover is opened (the same site
  check, the same outbound check), and make the same card live.
- **FR-015**: A session started again is the person's: no agent call
  drives it. It MUST end when the person stops it, when nobody has
  watched it for ten minutes, or when the agent next uses the page it
  is on (which starts a new session, on the page as the person left
  it).
- **FR-016**: A site the person was on in a session they started again
  and took over MUST be treated as any site they were on while in
  control: the agent acts there again only after the person's yes to
  opening it.
- **FR-017**: When the agent's browser can't take a session started
  again (it is in use, or the address is refused), the card MUST say
  why in sesh's words and nothing MUST change.
- **FR-018**: Starting again MUST be audited as the person's act, with
  no address in the row.

**What the agent is told**

- **FR-019**: The agent MUST be told, in sesh's fixed words and never
  from a page, when its owner stopped its session, and, as today, when
  its owner took over and handed back. It MUST NOT be told what the
  person did, saw or typed.
- **FR-020**: Nothing in this spec MUST loosen a rule of the browser's:
  a new site still asks, a page still goes only to a site its chat
  opened, a send is still held, a login is still the person's.

**Several at once** (User Story 4; in this spec only if the owner says
so)

- **FR-021**: Each chat and each background run of an agent MUST have
  a page of its own in the agent's one browser, which keeps its place
  between that chat's sessions. All of an agent's pages share its
  stored logins.
- **FR-022**: A session MUST wait only for the person's takeover of
  its own page; an agent's sessions on different pages MUST NOT wait
  for each other.
- **FR-023**: An agent MUST have at most a set number of pages open
  (an operator's setting, default 4). One more MUST close the page
  longest unused that has no live session; the chat it belonged to
  starts its next session from its last address.
- **FR-024**: Every rule the browser applies to its one page today
  MUST apply to each page by itself, with that page's own chat's or
  run's opened sites; one page MUST NOT be able to read, move or send
  through another.

### Key Entities

- **Browser session**: one piece of work's use of an agent's browser.
  It has an owner, an agent, the turn or run and the chat it belongs
  to, when it started, whether it is live, and, once ended, when and
  why it ended, the site it was on, the address to start it again
  from, and its last picture.
- **Session card**: the one card a session has in its chat. Live, it
  is the live view as today with "Stop"; ended, it is the kept picture
  with one line and "Start again".
- **Page** (User Story 4): where a chat's or a background run's
  sessions happen in the agent's browser. It outlives a session and
  keeps the place for the chat's next one.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a chat where the browser was used in three turns on
  three sites, each of the three cards shows its own site and picture,
  at the end of each turn and every time the chat is opened
  afterwards: 3 of 3, every time.
- **SC-002**: A card changes from live to ended within 3 seconds of
  its turn ending, with nothing reloaded by the person.
- **SC-003**: No card ever shows a picture from another chat's or
  another run's session: 0 in a test that runs two chats and a
  background run on three sites.
- **SC-004**: A person stops a session with one press, and the agent's
  next browser call in that turn is refused: 100% of the time.
- **SC-005**: A person gets from an ended card to driving the browser
  on the same page in 3 presses or fewer ("Start again", "Open",
  "Take over").
- **SC-006**: A session started again and left alone ends within 11
  minutes.
- **SC-007**: Every state of the card fits a 390 by 844 point phone
  screen without scrolling inside the card.
- **SC-008**: Another signed-in person is refused the card, the
  picture and the larger window of a session that isn't theirs: 100%
  of attempts.
- **SC-009** (User Story 4): a chat's page is where it was left after
  another chat and a background run used the browser: 100% of the
  time while the agent has no more pages than the limit.

## Assumptions

- A session is a turn's (or a background run's) use of the browser,
  not a whole chat's: the owner spoke of using the browser "a few
  times" in one chat and of each card as a session that completes.
- A session that ends on its own leaves its page open, so the chat's
  next turn goes on from where the last one stopped, as it does today.
  Only the person's "Stop" closes the page.
- The agent gets no tool to stop or start a session: its session
  starts with its first browser call and ends with its turn. The
  person's two buttons are the controls the owner asked for.
- "Start again" opens the kept address afresh. What was typed into the
  page and not sent is not brought back; a login is, because the
  browser keeps it.
- An ended picture is kept as the browser drew it, at the size the
  live view shows. It can show private things and is the person's
  own, kept on the gateway's volume as their sent files are.
- The limit of kept pictures is 200 a person, and the wait before an
  unwatched session started again ends is ten minutes; both can be
  operator settings if the plan finds a reason.
- sesh has no installs to carry over: cards drawn before this change
  need no path forward (sesh is built as if fresh).
- Until several sessions at once exist, an agent's browser has one
  page and so one live session; a second piece of work waits for it as
  it does today.
