# Feature Specification: Approvals a person can read

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-12-03

**Status**: Draft

**Input**: User description, on seeing the approval card in the chat: "Run by should not be configurable … what is shown to the person to approve should be a user friendly summary of what is being proposed, not a comprehensive dump of meta information into an html form." A mock-up of a summary card was shown and accepted ("Yes") on 2026-12-03.

**Numbering**: `main` holds up to `specs/030`, ADR 0036 and schema step 8 (checked 2026-12-03). `specs/031` (memory cards) is drafted and takes ADR 0037. This feature is `specs/032`; its ADR is 0038. It changes no schema.

## Context

When an agent wants to do something that needs a yes, the gateway shows
the person the action: on a page reached from their phone, and on a
card in the chat. Since specs/012 that view has shown the whole call:
every argument under a label, in a bordered box, with the rest listed
by their technical names and as raw JSON. It was built so that nothing
could hide. It reads like a form to fill in: facts that can't be
changed look editable, and the one sentence a person needs ("send this
email to the utility?") isn't there.

This feature keeps the guarantee and changes the reading. The person
sees a question in plain words, what will happen as a sentence or a few
labelled lines, only the real choices as controls, and buttons named
for the action. Everything the agent sent stays one tap away, exactly
as sent.

What must not be lost (specs/012, specs/013, ADR 0019):

- The gateway writes every word around the values. An agent never
  describes its own request.
- Nothing that changes what will happen is left out or cut short.
- A value is shown as text, never as markup; hidden characters are
  marked.
- Approving carries out exactly what was shown, once.

## User Scenarios & Testing *(mandatory)*

"The person" is the agent's owner.

### User Story 1 - Read a request at a glance (Priority: P1)

The person's agent wants to send an email. The card says "Send this
email?", then To, Subject and the text, and two buttons: Send and
Don't send. For a schedule it says "Start a schedule?", "Harbour watch
· every 4 hours, until 3 March 2027", the request quoted, the two
choices the person really has, and Approve and Deny.

**Why this priority**: it is the feature.

**Independent Test**: for each action that can ask, the rendered view
holds its question, its summary built from the request's own values,
its buttons' words, and no technical name, raw JSON or bordered value
box outside the details.

**Acceptance Scenarios**:

1. **Given** a request to send mail, **When** it is shown, **Then** the
   view asks "Send this email?", shows every recipient, the subject and
   the whole text, and offers Send and Don't send.
2. **Given** a proposed schedule, **When** it is shown, **Then** the
   view gives its name, when it runs and until when in one line, the
   request as a quotation, and the person's choices as the only
   controls.
3. **Given** any request, **When** it is shown, **Then** it is
   headed "Approval Required", the agent is named in the details, and
   nothing that can't be changed looks like a field.
4. **Given** the page on a phone and the card in the chat, **When** the
   same request is shown on each, **Then** both say the same thing.
5. **Given** an action with no summary of its own, **When** it asks,
   **Then** the view says which action it is in plain words and shows
   its values as labelled lines, never as a form.

### User Story 2 - Everything the agent sent is still there (Priority: P1)

Under the summary, "Exactly what will be done" opens the call: its name and
every argument, in full, as today.

**Why this priority**: the summary is only safe to trust if the whole
is there to check.

**Independent Test**: for a request with arguments the summary doesn't
name, the details hold each of them in full; a test compares the
details with the stored arguments, value for value.

**Acceptance Scenarios**:

1. **Given** any request, **When** the details are opened, **Then**
   every argument the agent sent is there, in full, under its name.
2. **Given** a request whose summary names every argument, **When** the
   details are opened, **Then** they still show the call as sent.
3. **Given** a decision already made, **When** the view is shown again,
   **Then** it says what was decided and what happened, once.

### User Story 3 - What needs a second look gets one (Priority: P1)

If a value holds hidden characters, or the summary couldn't show
something the way it shows the rest, the view says so above the
buttons and opens the details by itself.

**Why this priority**: a friendlier view must not be an easier one to
fool.

**Independent Test**: a request whose text holds a zero-width
character, and one with an argument the action's summary doesn't know,
each show the notice and open details; an ordinary request shows
neither.

**Acceptance Scenarios**:

1. **Given** a value with a hidden or direction-changing character,
   **When** the request is shown, **Then** a notice says so, the
   character is marked where it stands, and the details are open.
2. **Given** an argument the summary has no place for, **When** the
   request is shown, **Then** a notice says there is more than the
   summary shows, and the details are open.
3. **Given** many recipients or a long text, **When** shown, **Then**
   all of it is there: a long text scrolls within its box, and no
   recipient is replaced by a count.
4. **Given** text an agent wrote that reads like a summary or a button,
   **When** shown, **Then** it appears only as quoted text, inside the
   box for the value it came in.

### Edge Cases

- **A browser click or upload**: the site, the button and the file are
  what the gateway read from the page, as now; the summary is built
  from those.
- **A request that expired or was decided elsewhere**: the view says
  so and offers no buttons.
- **Standing rules** ("always allow"): offered under their own
  disclosure, below the buttons, as an extra and not the main choice.
- **A very long name or address**: wraps; never widens the card.
- **Right-to-left text**: shown in its own direction inside its box;
  the gateway's words around it keep theirs.
- **The eval's approver** reads a request's fields from the gateway's
  own record, not from this page: its checks are unchanged.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001**: Every action that can ask MUST have, in the gateway's
  code, a question in plain words, the words for its two buttons, and
  how its values are laid out: a headline, labelled lines, and quoted
  text. A test MUST fail for an asking action without them.
- **FR-002**: The view MUST show "Approval Required", the question,
  the summary, the person's choices if any, the buttons,
  and when the request expires; and nothing else above the details.
- **FR-003**: Every word of the summary other than the values MUST be
  the gateway's. No argument's value MUST ever be used as a label, a
  question or a button.
- **FR-004**: The summary MUST show in full every value that changes
  what will happen: no recipient, address, amount, time or text is
  shortened or counted instead of shown.
- **FR-005**: Values that can't be changed MUST be shown as plain text;
  only the person's choices are controls.
- **FR-006**: "Exactly what will be done" MUST show the call's name
  and every argument in full, and MUST be closed unless FR-007 opens
  it.
- **FR-007**: The view MUST show a notice above the buttons, and open
  the details, when a value holds a marked hidden character or when an
  argument has no place in the action's summary.
- **FR-008**: The page and the card MUST be rendered by the same code
  from the same record.
- **FR-009**: Approving MUST carry out exactly the stored request, as
  now; this feature changes no rule about what asks, what a choice may
  be, or what a standing rule covers.
- **FR-010**: Every rule above MUST have a test, including: an agent's
  text can't become a label or a button; a hidden character opens the
  details; an unknown argument opens the details; no value is cut.

### Key Entities

- **Summary layout**: per asking action, its question, button words
  and which values are the headline, the labelled lines and the quoted
  text. Code, not configuration.

## Success Criteria *(mandatory)*

- **SC-001**: A person can say what a request will do after reading
  only what is above the buttons, for every asking action.
- **SC-002**: No technical argument name or raw JSON appears above the
  details for any asking action that has a layout.
- **SC-003**: For every request the tests build, each stored argument
  appears in full in the view.
- **SC-004**: Every request with a hidden character or an unplaced
  argument shows the notice; no ordinary one does.
- **SC-005**: The card fits a 358-pixel-wide frame with no sideways
  scrolling, and its buttons are at least 40 pixels tall.

## Assumptions

- **"Outside your contacts" is not in this feature.** The mock-up
  showed a notice for recipients the person has never written to. That
  needs the person's contacts at the moment of asking, and is worth
  its own decision; here the notice covers hidden characters and
  unplaced arguments only.
- **The words are English**, as the rest of sesh's pages are.
- **The memory cards (specs/031) will use the same look**; this
  feature doesn't depend on them.
