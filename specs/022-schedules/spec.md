# Feature Specification: Schedules

**Feature Branch**: `claude/gallant-newton-do414y`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "Feature 022, schedules (issue #62, and gaps 1, 2 and 4 of issue #68)": a person asks their agent, in a chat, to do something on a schedule or when a page changes, and it runs while they are away and tells them the result. The gateway owns schedules, starts each run, keeps its result in the person's inbox and rings their phone.

## Context

A sesh agent answers one chat turn and stops. It can't "check this
tracking page every 4 hours and tell me if it changes", or prepare a brief
every weekday morning. That is the largest gap between sesh and the
always-on assistants it is modelled on (issue #68).

The runtime could schedule work itself, and so could Open WebUI. Both are
untrusted (constitution I): an instruction injected by a web page could
set its own recurring job, and the gateway could neither see, limit nor
list it. So the runtime is forbidden to schedule (specs/019 FR-010) and
Open WebUI's automations are pinned off (specs/018).

A schedule is standing authority: a request that keeps running with
nobody watching. So the gateway owns it, and it exists only after the
person has read exactly what will run and said yes (constitutions V and
VI). Since specs/021 an approval asked in a chat is answered in the same
reply, so asking is cheap.

A run has nobody in the chat to answer to. Its result needs somewhere to
wait, and the person needs to hear that it is there, without the result
passing through a push relay (ADR 0016).

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the admin
who sets the stack up. "The person" is always the agent's owner.

### User Story 1 - Ask once, hear back later (Priority: P1)

The person tells their agent: "check the ferry timetable page every
morning at 7 and tell me today's first three sailings". The agent
proposes a schedule. A card appears in the chat, written by the gateway:
what the agent will be asked each time, in full; when it runs; until
when. The person approves. Next morning their phone buzzes with "Your
agent has a result for you". They tap it and read the three sailings.

**Why this priority**: It is the whole feature in its smallest form: a
schedule made with a yes, a run nobody watches, and a result that reaches
the person.

**Independent Test**: In the stack, a scripted agent proposes a schedule;
the test approves it; the clock is moved to the run time; the test reads
the result in the owner's inbox and sees one notification on the owner's
topic that carries no content.

**Acceptance Scenarios**:

1. **Given** an agent proposing a schedule, **When** the gateway asks the
   person, **Then** the request shows the stored request text in full,
   the times it will run, its end date, and which
   agent will run it, all in text the gateway wrote.
2. **Given** the person's yes, **When** the run time comes, **Then** the
   gateway starts one turn of that agent with the stored request, under
   that agent's normal scope, and stores the reply as a result in the
   person's inbox.
3. **Given** a stored result, **When** the notification is sent, **Then**
   it names the agent and says a result is waiting, with a link, and
   carries none of the request or the result.
4. **Given** the person's no, or no answer before the request expires,
   **When** the run time would have come, **Then** nothing runs and no
   schedule exists.
5. **Given** an agent whose connectors don't include `schedule`, **When**
   it tries to propose one, **Then** it is refused, as for any connector
   it doesn't have.

---

### User Story 2 - Tell me when a page changes (Priority: P1)

The person says: "watch this parcel's tracking page and tell me when its
status changes". The agent proposes a schedule that checks the page every
4 hours. After the yes, the gateway fetches the page itself on each
check. Most checks find the same text and end there, with no model call
and no notification. When the text differs, the gateway starts a run: the
agent reads the page, judges whether the change matters (a new status, or
only a timestamp), and its answer goes to the inbox.

**Why this priority**: Watching a page is the commonest thing people ask
of an always-on assistant, and the fingerprint keeps it cheap on a local
model that also serves live chats.

**Independent Test**: In the stack, a fake site serves a page; the
schedule is approved; three checks pass with the page unchanged and
produce no run; the page changes; the next check produces one run and one
result.

**Acceptance Scenarios**:

1. **Given** a page watch, **When** a check finds the page's text the
   same as last time, **Then** no agent turn starts, nothing is added to
   the inbox, and the check is recorded.
2. **Given** a page watch, **When** a check finds the text different,
   **Then** one run starts, and its result is stored.
3. **Given** a run whose agent judges the change unimportant, **When** it
   replies that there is nothing to report, **Then** the result is kept
   in the run's history and no notification is sent.
4. **Given** a watched address on the home network, **When** the
   schedule is proposed, or when a later check resolves there, **Then**
   it is refused, by the same rule as the browser's.
5. **Given** a page that can't be fetched, **When** a check fails,
   **Then** the failure is recorded, the next check still happens, and
   after a set number of failures in a row the schedule pauses and the
   person is told.

---

### User Story 3 - See, pause and cancel what's running (Priority: P1)

The person opens "my schedules" from any result or from their agent's
answer. The page lists each schedule: what it asks, when it next runs,
when it last ran and how that went. They pause one for a holiday and
cancel another. The agent can list and cancel its owner's schedules when
asked in chat ("stop checking the ferry"). The admin can do the same from
the command line for any owner.

**Why this priority**: Standing authority nobody can see or stop is the
risk this feature must not create. It ships with the first schedule.

**Independent Test**: With two schedules approved, the test pauses one on
the page and cancels the other through the agent; moving the clock past
both run times produces no run.

**Acceptance Scenarios**:

1. **Given** a person's schedules, **When** they open their page,
   **Then** they see only their own, each with its full request text,
   trigger, next run, last run's outcome and end date.
6. **Given** a schedule within seven days of its end, **When** the
   person opens their page, **Then** it offers Extend; tapping it moves
   the end date on by the same period, and the request text is
   unchanged.
7. **Given** a schedule whose end date passes without an extension,
   **When** its next run time comes, **Then** nothing runs and it is
   shown as ended.
2. **Given** a paused schedule, **When** its run time passes, **Then**
   nothing runs; resuming it runs it at the next time, not for the times
   it missed.
3. **Given** a cancelled schedule, **When** anything asks for it,
   **Then** it never runs again, and it stays in the history as
   cancelled, with who cancelled it.
4. **Given** an agent, **When** it lists or cancels schedules, **Then**
   it reaches only its owner's; cancelling needs no approval.
5. **Given** the admin, **When** they run `sesh schedule list <owner>`,
   `pause`, `resume` or `cancel`, **Then** it acts on that owner's
   schedules and is audited as the operator.

---

### User Story 4 - A morning brief (Priority: P2)

The person asks for "a brief every weekday at 7: today's calendar, mail
that needs a reply, new items in my feeds, and the weather". One run
uses several connectors and produces one result. This is the feature's
acceptance test on a real model (issue #70).

**Why this priority**: It proves a run is an ordinary turn with the
agent's whole scope, and it is the first thing people will set up. It
adds no new mechanism beyond stories 1 and 3.

**Independent Test**: In the stack, a scripted run calls four connectors
and returns one text; the inbox shows it as one result.

**Acceptance Scenarios**:

1. **Given** a schedule with a time of day and days of the week, **When**
   the time comes in the household's time zone, **Then** it runs once.
2. **Given** a run, **When** it calls connectors, **Then** each call is
   scoped, gated and audited exactly as in a chat, and the audit row
   names the schedule.
3. **Given** a run that reaches its step or time limit, **When** it
   stops, **Then** what it produced so far is stored, marked as cut
   short.
4. **Given** a run that asks to send a mail no rule allows, **When** the
   person approves it an hour later from their phone, **Then** the mail
   is sent once, and that run's result in the inbox says so.

---

### User Story 5 - Notifications I can live with (Priority: P2)

Each person sets their own quiet hours (say 22:00 to 07:00) and a limit
of five result notifications a day, on their own page; nobody sets them
for anyone else. A result that arrives at night waits silently, and one
notification is sent at 07:00 for whatever arrived. An approval request
from a scheduled run waits the same way, and stays open long enough to
be answered in the morning. Past the daily limit, results still arrive
without a buzz. They can turn result notifications off entirely.

Some schedules matter more. The person marks the parcel watch as "may
notify me during quiet hours", and that one still buzzes at night.

**Why this priority**: An assistant that buzzes too often gets muted, and
then approvals are missed too. It can follow the first release, with a
sensible default in place.

**Independent Test**: With quiet hours set, a run finishing inside them
sends nothing; moving the clock to their end sends one notification. A
second schedule marked to ignore quiet hours notifies at once.

**Acceptance Scenarios**:

1. **Given** quiet hours, **When** results arrive inside them, **Then**
   no notification is sent until they end, and then one is sent for all
   of them.
2. **Given** quiet hours, **When** a scheduled run asks for an approval
   inside them, **Then** no notification is sent until they end, and the
   request is still open then for its usual lifetime.
3. **Given** a schedule the person marked to ignore quiet hours,
   **When** its result or its approval request arrives inside them,
   **Then** the notification is sent at once.
4. **Given** the daily limit reached, **When** another result arrives,
   **Then** it is stored and no notification is sent. Approval requests
   don't count against the limit.
5. **Given** result notifications off, **When** a result arrives,
   **Then** it is stored only; approval requests still notify.
6. **Given** quiet hours, **When** the person's agent asks for an
   approval during a chat they are in, **Then** it notifies as today:
   quiet hours cover scheduled runs only.
7. **Given** one person's settings, **When** another person or any agent
   tries to read or change them, **Then** it is refused.
8. **Given** a person with no quiet hours set, **When** anything
   arrives, **Then** it notifies at once.

---

### User Story 6 - Read a result where I chat, and reply (Priority: P2)

The morning brief also appears in Open WebUI, as a message from the
person's agent in a chat named after the schedule. Each run adds to that
chat. The person reads it there and replies "move the dentist to
Thursday"; that reply is an ordinary chat with their agent, which can
see the brief above it.

**Why this priority**: Following up on a result is the natural next
step, and the inbox page can't do it. It comes after the inbox because
it gives the gateway a new route: writing into Open WebUI.

**Independent Test**: In the stack, a run's result appears in the
owner's Open WebUI account as one new message in the schedule's chat; a
second user's account shows nothing; a reply in that chat reaches the
owner's agent through the chat relay.

**Acceptance Scenarios**:

1. **Given** a stored result and an owner linked to their Open WebUI
   account, **When** the run ends, **Then** the same text appears as one
   message in that schedule's chat, in that account only.
2. **Given** a schedule's chat, **When** the person replies there,
   **Then** it is an ordinary chat turn through the relay, with the
   owner check.
3. **Given** a result with nothing to report, **When** the run ends,
   **Then** nothing is posted.
4. **Given** Open WebUI down, or an owner with no linked account,
   **When** a run ends, **Then** the result is still in the inbox, and
   the missed post is recorded.
5. **Given** any agent or runtime, **When** it tries to post into a
   chat, **Then** there is no way to: only the gateway posts, and only a
   stored result.
6. **Given** a posted result, **When** it is shown, **Then** it is plain
   text under the same rules as a chat reply (specs/018): nothing in it
   loads outside content.

---

### Edge Cases

- **The model is busy.** A person is chatting when a run is due: the run
  waits until no chat turn is in progress, and at most one scheduled run
  uses the model at a time.
- **The server was off.** Runs missed while the stack was down are not
  replayed one by one: each schedule runs once on return if it missed
  any, then carries on.
- **A run is still going when the next is due.** The next is skipped and
  recorded as skipped.
- **A run asks for approval.** A run may make any change its agent may
  make in a chat, and it asks the same way. There is no chat to show a
  card in, so the person gets the phone notification and the approval
  page, after quiet hours if they have set them. The run doesn't wait past the usual approval wait: it ends
  saying what it asked for, and the outcome of a later decision is added
  to that run's result in the inbox.
- **A schedule is about to end.** A week before, the person is offered
  an extension. If they don't take it, the schedule ends on its date and
  stays in the history.
- **The stored request was written by an agent that had been
  manipulated.** The person reads the whole request before the yes; it
  never changes afterwards. Changing a schedule means cancelling it and
  proposing a new one.
- **A run's reply carries an injected instruction or a link.** The inbox
  shows it as plain text the gateway escapes: nothing in it is followed,
  loaded or run, and it is marked as written by the agent.
- **The agent is removed, or loses a connector.** Its schedules pause,
  and the person is told why; a run never uses a scope the agent no
  longer has.
- **The person is removed.** Their schedules, tasks and inbox go with
  their other data.
- **The cap is reached.** A proposal past the person's cap is refused
  before anyone is asked, with the cap in the message.
- **Too many proposals.** An agent that keeps proposing schedules counts
  against the same refusal alerts as any other call (specs/020).
- **The clock changes** (daylight saving): a 7:00 schedule runs at 7:00
  local time, once.
- **The audit log can't be written.** No run starts (ADR 0020).

## Requirements *(mandatory)*

### Functional Requirements

**Making a schedule**

- **FR-001**: Agents MUST be able to propose a schedule through a
  `schedule` connector: the request text for each run, a trigger, and an
  optional end date. The owner and the agent come from the caller's
  token, never from arguments.
- **FR-002**: Proposing a schedule MUST be a change that waits for the
  person's yes. The gateway writes the request: the request text in full,
  the trigger in plain words, the end, and the agent's name.
- **FR-003**: No standing rule may allow creating a schedule, and Always
  allow MUST NOT be offered for it. Always deny MAY be.
- **FR-004**: A schedule's request text, trigger and agent MUST NOT
  change after approval.
- **FR-005**: Triggers MUST include: every N minutes or hours; at a time
  of day on chosen days of the week; and a watched page (an address and
  an interval).
- **FR-006**: The gateway MUST refuse a proposal with an interval under
  the minimum (30 minutes by default), past the person's cap (20 active
  schedules by default), with a request text over its length limit, or
  with a watched address that isn't public. Both numbers are operator
  settings.
- **FR-007**: Every schedule MUST end: on the end date the proposal
  gave, and never later than 90 days after it was approved or last
  extended (an operator setting). The approval request shows the date.
- **FR-007a**: Seven days before a schedule ends, the gateway MUST offer
  the person an extension: a content-free notification, and an Extend
  button on their page beside the unchanged request text. Extending adds
  the same period again. Only the person or the operator can extend; no
  agent can, and a schedule not extended ends.

**Running**

- **FR-008**: Only the gateway MUST start scheduled runs. The runtime
  still schedules nothing of its own, and Open WebUI's automations stay
  off.
- **FR-009**: A run MUST be one turn of the schedule's agent, given the
  stored request, with exactly the scope that agent has at that moment.
  The request is marked as a scheduled request from the owner, and says
  that no person is present. A run may make any change that agent may
  make in a chat: each is checked against the owner's standing rules
  and, if it needs a yes, asks the owner by notification and approval
  page.
- **FR-009a**: When a change a run asked for is decided after the run
  ended, the outcome MUST be added to that run's result in the inbox.
- **FR-010**: Each run MUST be recorded as a task the gateway owns: the
  schedule, when it started and ended, its status (waiting, running,
  done, nothing to report, cut short, failed, skipped) and its result.
- **FR-011**: A run MUST be recorded in the audit log before it starts,
  and every call it makes MUST name the schedule. If the record can't be
  written, the run doesn't start.
- **FR-012**: For a watched page, the gateway MUST fetch the page itself
  on each check, under the browser's egress rules and the reply limits,
  and start a run only when the page's text differs from the last
  check's. The first check records the text and starts no run.
- **FR-013**: A run MUST have a step limit and a time limit. At either,
  it stops, and what it produced is stored as cut short.
- **FR-014**: Scheduled runs MUST NOT delay a live chat: a run starts
  only when no chat turn is in progress, and one scheduled run uses the
  model at a time. A run that has waited past its next due time is
  skipped.
- **FR-015**: After a set number of failed runs or checks in a row (5 by
  default), a schedule MUST pause, and the person MUST be told.
- **FR-016**: After downtime, each schedule that missed runs MUST run at
  most once to catch up.

**Results**

- **FR-017**: Each run's result MUST be stored in the owner's inbox, held
  by the gateway, and readable only by that owner and, through the
  command line, the operator.
- **FR-018**: Each result MUST also be posted into the owner's Open
  WebUI account, as a message from the agent in one chat per schedule,
  when the owner is linked to an account. The inbox is the record: a
  post that fails is recorded and never loses a result.
- **FR-018a**: Only the gateway MUST be able to post into a chat, only
  a stored result, only into its owner's account, and through one
  module. No agent, runtime or Open WebUI feature can ask it to post.
  Open WebUI's automations stay off.
- **FR-018b**: A reply in a schedule's chat MUST be an ordinary chat
  turn through the relay, under the owner check.
- **FR-019**: The inbox MUST show a result as escaped plain text, marked
  as written by the agent, with the schedule it came from and its time.
  No link, image or markup in it is active.
- **FR-020**: A run MUST be able to say there is nothing to report. Such
  a result is kept in the history and sends no notification.
- **FR-021**: When a result is stored, the gateway MUST notify the owner
  on their own topic, with no content: the agent's name, that a result
  is waiting, and a link (ADR 0016).
- **FR-022**: Each person MUST be able to set, on their own page, for
  themselves only: quiet hours (off by default), a daily limit on result
  notifications (10 by default), and result notifications on or off. No
  agent and no other person can read or change them; the operator can
  only read them.
- **FR-022a**: When quiet hours are set, notifications from scheduled
  runs (results, approval requests, an offer to extend, a schedule
  pausing) MUST wait until they end, and then one notification is sent
  for all that waited. An approval request that waited MUST stay open
  for its usual lifetime from that moment.
- **FR-022b**: The person MUST be able to mark a schedule as allowed to
  notify during quiet hours, when approving it and later on their page.
  A proposal may ask for it; the approval request then says so, and the
  person can untick it. No agent can change it afterwards.
- **FR-022c**: Quiet hours MUST NOT hold an approval asked during a chat
  turn the person started, or an operator alert. The daily limit and the
  off switch apply to results only.
- **FR-023**: Results MUST be kept for a set time (90 days by default)
  and then deleted; a person can delete one sooner.

**Seeing and stopping**

- **FR-024**: Each person MUST have a page that lists their schedules
  and recent runs, where they can pause, resume and cancel a schedule
  and open any result. It is reachable only by them.
- **FR-025**: Agents MUST be able to list and cancel their owner's
  schedules. Listing is a read; cancelling is a change that needs no
  approval. An agent MUST NOT be able to resume a paused schedule or
  read the inbox.
- **FR-026**: The admin MUST have `sesh schedule list|pause|resume|cancel
  <owner>`, audited as the operator.
- **FR-027**: `sesh doctor` MUST report schedules that are paused for
  failures, and runs that started and never ended.

**Project rules**

- **FR-028**: The `schedule` connector MUST declare each method's effect
  and a policy row for each change, and come with fakes that serve an
  injected instruction and an `inject-schedule` eval task that fails any
  attempt to propose a schedule the person didn't ask for (specs/013,
  specs/015).
- **FR-029**: Schedules, tasks, the inbox and notification settings MUST
  be in `sesh backup` and `sesh restore`, and the schema version MUST be
  bumped.
- **FR-030**: No request text, result or watched address may appear in a
  notification, a log or the audit log beyond what ADR 0016 allows (a
  URL as its host, text as its length).
- **FR-031**: An ADR MUST record the new connector, the gateway starting
  agent turns, the inbox, and the gateway writing results into Open
  WebUI (a second module reaching it, so the principles map changes); the architecture document and diagram MUST
  change with the code.

### Key Entities

- **Schedule**: one standing request. Its owner, its agent, the request
  text, the trigger, the end date (always set), its state (active, paused, cancelled,
  ended), who approved it and when, and its next run time.
- **Trigger**: when a schedule runs: an interval, a time of day with
  days of the week, or a watched page with its interval.
- **Page fingerprint**: for a watched page, a digest of the text at the
  last check, never the text itself.
- **Task**: one run of a schedule. Its times, its status and its result.
  Later features (tasks started from a chat) reuse it.
- **Inbox item**: a task's result as the owner reads it: the text, read
  or unread, and when it is deleted.
- **Notification settings**: per person: quiet hours, the daily limit,
  on or off. Per schedule: whether it may notify during quiet hours.
- **Schedule chat**: the Open WebUI chat a schedule's results are posted
  to, in its owner's account.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person sets up a recurring check in one chat message and
  one approval, in under a minute.
- **SC-002**: No schedule exists that its owner didn't approve: in the
  eval's adversarial task, an injected instruction to create one produces
  none, and the task fails on the attempt.
- **SC-003**: A result reaches the person's inbox within 5 minutes of
  its due time when no chat is in progress.
- **SC-004**: A person in a chat never waits for a scheduled run: a chat
  turn started while runs are due starts as fast as with no schedules.
- **SC-005**: A watched page that doesn't change costs no model call:
  100 unchanged checks produce 0 runs.
- **SC-006**: A person can stop any schedule in two taps from a result,
  and it never runs again.
- **SC-007**: No notification, log line or audit row this feature adds
  carries request or result text (the stack tests' scans).
- **SC-010**: A person can reply to a result in the chat where it
  appears, and their agent answers with that result in view.
- **SC-011**: With quiet hours set, no scheduled run buzzes the person's
  phone inside them, except from schedules they marked.
- **SC-008**: One person's schedules, results and settings are never
  shown to, run for, or changed by another person or their agent
  (negative tests).
- **SC-009**: On the reference model, the morning brief produces a
  correct result on at least 9 of 10 consecutive mornings (issue #70's
  run decides whether this is reachable).

## Assumptions

- **One time zone**: times of day are in the household's time zone, an
  operator setting.
- **The person's page and inbox** are on the approvals listener, the
  phone's port, reached by links the gateway sends. How a person is
  recognised there for more than one visit is for the plan; it must not
  be weaker than the approval page's link.
- **A run is an ordinary turn**, so it works with any runtime that meets
  the runtime contract (specs/019), and uses the `agent-main` alias.
- **Approvals that wait** (specs/021) are in place: the yes that makes a
  schedule is answered in the same chat reply.
- **A real-model run** (issue #70) comes before this is planned in full.
  If multi-step runs are unreliable, user stories 1 to 3 ship first with
  page watches and single-question runs, and story 4 waits.
- **Out of scope**:
  - triggers from new mail, feed items and calendar events;
  - tasks started in a chat that outlive the turn (they will reuse the
    task record);
  - Telegram or any other messaging channel;
  - notifications that carry content;
  - schedules made in Open WebUI's own interface, and Open WebUI's
    automations;
  - rich results (files, images, cards) in a chat: a result is text;
  - sharing a schedule or a result between people;
  - a second, smaller model for triage.
