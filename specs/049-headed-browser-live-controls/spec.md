# Feature Specification: A headed browser the person can really drive

**Feature Branch**: `claude/headed-browser-live-controls`
**Created**: 2026-12-12
**Status**: Draft
**Input**: "The browser should not be headless. When I take over I need real controls: an address bar, back and forward, hover, drag, selecting, right-click, shortcuts. And I can't see where anything is being clicked." (ADR 0050; the browser is specs/010, the live view ADR 0014 and ADR 0043 d12, d13.)

## Why

A person asked their agent to search a shop with `browser`. The shop
refused the agent's browser. They opened the live view and pressed
"Take over", and found they could do almost nothing: one left click,
the wheel, typing and thirteen keys. They could not go to another
address, go back, hover a menu, drag, select text or right-click, and
at no point could they see where the agent, or they, had clicked.

Three things follow, and this spec holds all three:

1. The agent's browser is a headless one. It should be an ordinary
   browser with a window, on a display nobody sits at.
2. The larger window should let the person really use the browser
   while they are in control.
3. The live view should show a pointer: where the agent clicks and
   types, and where the person's pointer is while they are in control.

None of this is a disguise. sesh does not try to pass for a person or
to get round a site's bot detection: a site may still refuse the
agent's browser, and that is the site's to decide.

## User Scenarios & Testing

### User Story 1 - The person takes over and really uses the browser (Priority: P1)

Ana's agent is stuck on a page. She opens the live view's larger
window and takes over. She types an address in the address bar and
goes there, goes back, hovers a menu so it opens, drags a slider,
selects a line of text, double-clicks a word, right-clicks where the
site has its own menu, holds Shift and clicks, presses Shift+Tab, and
uses select all, cut, copy and undo. Then she hands back, and the
agent carries on from the page she left.

**Why this priority**: it is what the person could not do, and why a
takeover was close to useless.

**Independent Test**: with the screen faked at the seam, each message
of the larger window becomes exactly one input of the fixed set, only
while that window is in control; with Chromium faked, each input
becomes the CDP calls it should; on a real Chromium, a drag selects
text, a double-click selects a word, select all and cut empty a
field, and back and forward move through the history.

**Acceptance Scenarios**:

1. **Given** ana is in control, **When** she types `example.org/a` in
   the address bar and presses Enter, **Then** her agent's browser
   opens `https://example.org/a`, and the bar shows where the browser
   is from then on, as the page moves.
2. **Given** she types an address on the home network, a `file:` or
   `javascript:` address, an address with a password in it, or words
   that are no address, **Then** nothing is opened and the window says
   why, in the same words the agent would be told.
3. **Given** a page she opened then loads a part from, or redirects
   to, the home network, **Then** the egress port refuses it, as it
   does for the agent.
4. **When** she presses back, forward or reload, **Then** the browser
   goes to that entry of its history, or loads the page again; with
   nothing to go back to, nothing happens.
5. **When** she moves the pointer, presses, drags and lets go,
   double-clicks or right-clicks, **Then** the page gets the same:
   hover, a drag, a selection, a word selected, its own context menu's
   event.
6. **When** she holds Shift, Alt or the command key (Ctrl, or ⌘ on a
   Mac) with a click or one of the special keys, **Then** the page
   gets the key or click with that modifier.
7. **When** she uses select all, copy, cut, undo or redo, **Then** the
   browser does it. **When** she pastes, **Then** the text of her own
   clipboard is typed into the page.
8. **Given** she is not in control, or she is in the small view in
   the chat, **Then** none of this is passed on.
9. **Given** she has handed back, **Then** the agent's next result
   says its owner took over and gave it back, never where she went or
   what she typed, and the audit log holds counts of her input by
   kind, never an address, a key or a text.

### User Story 2 - The live view shows where the pointer is (Priority: P1)

Ana watches her agent work in the chat. When the agent clicks a
button, a pointer glides to it and a ring marks the click; when it
types in a field, the pointer goes to the field. While ana herself is
in control, her own pointer is drawn the same way, in her window and
in the small view.

**Why this priority**: without it nobody can tell what was clicked,
which is half of why watching is worth anything.

**Independent Test**: with Chromium faked, a click, a typing and a
login each send the point they act at as a fraction of the picture,
and nothing is evaluated in the page for it; the live view's socket
sends each point to every window of that session; a still of the card
shows the pointer over the picture.

**Acceptance Scenarios**:

1. **Given** a live view is open, **When** the agent clicks element
   `n`, **Then** every window of that session is sent the point and
   that it was a click, and draws the pointer there over the picture.
2. **When** the agent types into a field or its login is filled,
   **Then** the pointer goes to that field; nothing of what was typed
   is sent.
3. **Given** ana is in control, **When** she moves and clicks,
   **Then** the small view (and any other window of hers) shows her
   pointer and her clicks.
4. **Then** the page itself never holds the pointer: nothing is added
   to it, its scripts can't see or move it, and the agent's snapshot
   of the page is unchanged by it.

### User Story 3 - The agent's browser is an ordinary, headed one (Priority: P1)

The operator runs `sesh up`. Each agent's browser container starts a
display of its own and Chromium on it, with a window, as Chromium
runs on a desktop. Everything the browser did before it still does:
the agent's tools, logins, downloads, uploads, the live view.

**Why this priority**: the person asked for it, and the two stories
above are built on the same seam.

**Independent Test**: the real-browser test starts the image as the
install does and finds a browser that isn't headless, focused, with
a page 1280 by 800; every step that test already had still passes.

**Acceptance Scenarios**:

1. **Given** the browser image, **When** its container starts with the
   install's protections (read-only root, no capabilities, the seccomp
   profile, Chromium's own sandbox on), **Then** Chromium runs with a
   window on the container's own display, and no flag asks for a
   headless one.
2. **Then** the page is 1280 by 800 CSS pixels, and is the focused
   page of a focused window.
3. **Then** the display is reachable only from inside that container:
   it listens on no network.
4. **Given** a link or a script opens a new window, **Then** it opens
   in the agent's one page instead, if its address may be opened, and
   the page the live view shows stays the page the agent drives.
5. **Given** a page shows a dialog of its own (an alert, a question, a
   prompt), **Then** it is closed at once, answered "no", so the page
   neither waits unseen nor is answered "yes" by nobody; "leave this
   page?" is answered yes, so a navigation is never held.
6. **Then** nothing about the browser is disguised: its user agent,
   its `navigator.webdriver` and every other mark are Chromium's own.

### Edge Cases

- A takeover ends (handed back, the window closed, its time up) while
  a button is held: the next press, the agent's or the person's,
  starts clean.
- The person types an address while the browser is somewhere else:
  the bar keeps what they are typing until they send it or leave it.
- The address the browser is at is long, or holds text that isn't a
  plain address: the bar shows it as text, cut at a limit, and nothing
  of it is ever markup.
- Two windows of the same person: only the one in control acts; both
  show the pointer.
- A site's own context menu, a `select`'s list and the browser's own
  menus are the browser's windows, which the picture doesn't show: a
  right-click reaches the page (its own menu works), and a `select`
  is changed with the keys.
- Nothing opens a second tab: there is one page.
- A click of the agent's that opens a new window: the address opens
  in the one page a moment later, so the snapshot that click returns
  may still be the page it clicked on; its next one is the new page.
- A character typed with a dead key or an input method (é by two
  keys, Chinese by a composer) doesn't arrive as a key, as before
  this change: it can be pasted.
- No viewer: no pictures and no points are sent anywhere.

## Requirements

### Functional Requirements

**The browser**

- **FR-001**: Each agent's browser MUST run headed, on a virtual
  display inside its own container. No flag or setting asks Chromium
  for a headless mode.
- **FR-002**: The display MUST be reachable only inside the
  container: no TCP listener, no socket outside the container's own
  filesystem.
- **FR-003**: The container's protections MUST stay as they are: the
  same seccomp profile, no capability, read-only root, Chromium's own
  sandbox on, one network.
- **FR-004**: sesh MUST NOT disguise the browser: no changed user
  agent, no patched `navigator.webdriver`, no script added to a page
  to hide anything, no fingerprint or proxy trick.
- **FR-005**: The page MUST be 1280 by 800, focused, whatever the
  browser's own bars take.
- **FR-006**: A new window a page opens MUST be closed and its
  address opened in the agent's one page, if `sites.rs` lets it.
- **FR-007**: A page's own dialog MUST be closed at once: dismissed,
  or accepted when it asks to leave the page.

**The person's controls**

- **FR-008**: The larger window MUST have an address bar with back,
  forward and reload, usable only while its person is in control. The
  bar shows the browser's address as outside text, bounded.
- **FR-009**: An address the person sends MUST pass the same check as
  the agent's (`sites::check_url`) before the browser sees it; one
  without a scheme is taken as `https://`. Text that is no address is
  refused: the bar searches nothing.
- **FR-010**: Back and forward MUST apply the same check to the entry
  they go to.
- **FR-011**: The window MUST pass on pointer movement, a press and a
  release of the left or right button with its click count, the
  wheel in both directions, typed and pasted text, the special keys,
  each with Shift, Alt and the command key, and the editing commands
  select all, copy, cut, undo and redo. Anything else is dropped.
- **FR-012**: The person's input MUST still be taken only from the
  larger window, and only while its grant is in control.
- **FR-013**: Nothing on a page MUST reach the person's own
  clipboard: copy and cut act on the browser's. A paste types the
  person's clipboard text.
- **FR-014**: The core MUST name no feature: the inputs, the points
  and the address are the session model's, and reach the browser
  through its `Screen`.

**The pointer**

- **FR-015**: The gateway MUST send every window of a session the
  point of each of the agent's clicks and of each field it types in
  or fills, and of the person's pointer while they are in control, as
  a fraction of the picture, beside the pictures.
- **FR-016**: The live view MUST draw the pointer over the picture,
  in the card and in the larger window, and mark a click. Nothing is
  added to the page for it.

**What is kept**

- **FR-017**: The audit log MUST hold the person's input as counts by
  kind (presses, wheel, text, keys, editing commands, navigations and
  refused navigations), never an address, a key, a text or a point.
- **FR-018**: The agent MUST be told only that its owner took over
  and gave the session back, as now.
- **FR-019**: The agent's tools MUST stay the closed list they are;
  none takes a script, and the only script evaluated in a page is
  `page.js`, which returns no field's value.
- **FR-020**: A login the person types while in control is theirs:
  the gateway MUST NOT store, log, audit or return it, and the
  window MUST say that what they sign in to stays signed in for the
  agent. (Amended by ADR 0056: the agent acts again on a site the
  person was on only after `browser.open` asks them, and the window
  says so.)

### Key Entities

- **Input**: one act of the person, from a fixed set: a move, a press,
  a release, a wheel, a text, a key, an editing command, back,
  forward, reload, an address.
- **Mark**: what the live view draws beside the picture: a point (and
  whether it was a click), or the session's address.

## Success Criteria

- **SC-001**: In control, a person can reach any public address, go
  back, open a hover menu, drag, select and copy within the page, and
  use a site's own context menu, without leaving the window.
- **SC-002**: Every click the agent makes while a live view is open is
  shown at its place within a quarter of a second of the click.
- **SC-003**: No address on the home network is opened from the
  address bar, in any spelling the agent's check refuses.
- **SC-004**: After any takeover, the audit log and the agent's
  context hold nothing the person typed, pasted or navigated to.
- **SC-005**: The real-browser test passes on the headed browser with
  every step it had.

## Decisions made in place of clarifications

Nobody was there to ask, so each open question took the most
conservative answer that still does what was asked.

- **D1. The address bar opens addresses and searches nothing.** Text
  with a space, or that isn't an address, is refused. A search would
  send what the person typed to a search engine nobody chose.
- **D2. A person's navigation is audited as a count** (`go`, and
  `refused`), never its address. The rule for the live view is that
  the person's input is counted, never recorded; an address is typed
  text, and can hold a search or a token. The egress port still
  applies its rule to every host.
- **D3. Nothing on a page reaches the person's clipboard.** Copy and
  cut act on the browser's own clipboard. Bringing a selection out
  would need the gateway to read what is selected, which can be a
  field's value, and `page.js` returns none. A paste types the
  person's own text, as it did.
- **D4. The command key is one modifier**: Ctrl, or ⌘ on a Mac,
  reaches the browser as Ctrl, since the browser runs on Linux.
- **D5. The left and right buttons only.** A middle click opens a new
  tab or pastes the display's selection; neither is wanted.
- **D6. Editing commands are a closed list** (select all, copy, cut,
  undo, redo), not "any key with Ctrl": a chord the browser itself
  would act on (close the tab, open its tools) is never sent.
- **D7. The pointer is drawn by the live view, from numbers.** The
  page holds nothing of it.
- **D8. A new window opens in the one page.** Headed, a new tab would
  hide the page the agent drives and the live view shows.
- **D9. A page's dialog is answered "no" at once.** The picture can't
  show it, so nobody could answer it; "no" changes nothing.
- **D10. No window manager.** The gateway sizes the window and
  brings the page to the front over CDP; one more program in the
  container would do nothing else.
- **D11. A takeover login stays the person's own act.** It is not
  recorded as a stored login, makes no standing rule and is not
  asked for on a card: the person did it themselves, in their own
  window, at an address they can read. The window says the agent
  stays signed in.
- **D12. Xvfb has no row in `MINIMUM_VERSIONS`.** It reads nothing
  untrusted but what Chromium, already the untrusted party in that
  container, draws on it, as the same user, with the same reach.

## Assumptions

- A host that runs the browser today runs it headed: Xvfb needs
  nothing the container doesn't already allow (checked with the
  install's protections on this change's image).
- The live view's picture stays Chromium's screencast of the page;
  the browser's own bars, menus and dialogs are not in it.
- An install is rebuilt, not migrated (ADR 0043 d30): nothing keeps a
  headless browser running.
