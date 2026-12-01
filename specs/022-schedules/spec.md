# Feature Specification: Schedules

> **Amended by specs/024 (ADR 0031)**: a main chat is named by the agent's display name (`sesh` by default), not its id; a scheduled run is told who it is and that nobody is in the chat by the identity block, before the schedule's own text.

**Feature Branch**: `claude/gallant-newton-do414y`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "Feature 022, schedules (issue #62, and gaps 1, 2 and 4 of issue #68)": a person asks their agent, in a chat, to do something on a schedule or when a page changes, and it runs while they are away and tells them the result. The gateway owns schedules and starts each run. Clarified on 2026-12-01: the chat is the surface for everything a schedule produces (no separate inbox); a run may make changes, asking as a chat does; every schedule ends, with an offer to extend; each person sets their own quiet hours.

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

A run has nobody waiting for its reply. People already read and answer
their agent in one place, the chat, so that is where a run's output
goes: the gateway posts it into a chat in the owner's Open WebUI account,
and rings their phone without content (ADR 0016). Nothing but the gateway
can post there. Today nothing in sesh writes into a chat except as the
reply to a person's own message, so this is a new route for the gateway.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the admin
who sets the stack up. "The person" is always the agent's owner.

### User Story 1 - Ask once, hear back in the chat (Priority: P1)

The person tells their agent: "check the ferry timetable page every
morning at 7 and tell me today's first three sailings". The agent
proposes a schedule. A card appears in the chat, written by the gateway:
what the agent will be asked each time, in full; when it runs; until
when. The card also asks where results should go: "this chat" or "my
main chat with this agent". The person picks this chat and approves. The
gateway adds a message to it saying what was approved.

Next morning their phone buzzes with "Your agent posted a result". They
tap it and the chat opens on the three sailings, as a message from their
agent. They reply "and the last one back?", and the agent answers, with
the morning's result in view.

**Why this priority**: It is the whole feature in its smallest form: a
schedule made with a yes, a run nobody watches, a result where the
person already talks to their agent, and a way to follow up.

**Independent Test**: In the stack, a scripted agent proposes a schedule;
the test approves it; the clock is moved to the run time; the test finds
one new message in the schedule's chat in the owner's Open WebUI account,
none in another user's, and one content-free notification on the owner's
topic; a reply in that chat reaches the owner's agent through the relay.

**Acceptance Scenarios**:

1. **Given** an agent proposing a schedule, **When** the gateway asks the
   person, **Then** the request shows the stored request text in full,
   the times it will run, its end date, and which agent will run it, all
   in text the gateway wrote.
2. **Given** an approval request for a schedule, **When** the person
   reads it, **Then** it offers two places for the output: the chat the
   schedule was asked for in, and their main chat with that agent. The
   person chooses; the agent may suggest one, and can't choose.
3. **Given** the person's yes, **When** the schedule is made, **Then**
   the gateway posts a message in the chosen chat, in the owner's Open
   WebUI account: the request, the trigger and the end date.
3a. **Given** "my main chat" chosen and no main chat yet for that agent,
   **When** the schedule is made, **Then** the gateway creates it, named
   after the agent, and it is the main chat for every later schedule of
   that agent.
3b. **Given** an approval answered from the phone's page, where there is
   no chat to mean "this chat", **When** the person chooses, **Then**
   "this chat" still means the chat the agent asked in.
3. **Given** a schedule, **When** its run time comes, **Then** the
   gateway starts one turn of that agent with the stored request, under
   that agent's normal scope, and posts the reply as one message from
   the agent in the schedule's chat, in that account only.
4. **Given** a posted result, **When** the notification is sent, **Then**
   it names the agent and says a result was posted, with a link to the
   chat, and carries none of the request or the result.
5. **Given** a schedule's chat, **When** the person replies there,
   **Then** it is an ordinary chat turn through the relay, under the
   owner check, and the agent sees the results above.
6. **Given** the person's no, or no answer before the request expires,
   **When** the run time would have come, **Then** nothing runs and no
   schedule or chat exists.
7. **Given** an owner not linked to an Open WebUI account, **When**
   their agent proposes a schedule, **Then** it is refused before anyone
   is asked, saying why.
8. **Given** any agent, runtime or Open WebUI feature, **When** it tries
   to post into a chat, **Then** there is no way to: only the gateway
   posts, and only what a run or the gateway itself produced.
9. **Given** an agent whose connectors don't include `schedule`, **When**
   it tries to propose one, **Then** it is refused, as for any connector
   it doesn't have.

---

### User Story 2 - Tell me when a page changes (Priority: P1)

The person says: "watch this parcel's tracking page and tell me when its
status changes". The agent proposes a schedule that checks the page every
4 hours. After the yes, the gateway fetches the page itself on each
check. Most checks find the same text and end there, with no model call,
no post and no notification. When the text differs, the gateway starts a
run: the agent reads the page, judges whether the change matters (a new
status, or only a timestamp), and its answer is posted in the chat.

**Why this priority**: Watching a page is the commonest thing people ask
of an always-on assistant, and the fingerprint keeps it cheap on a local
model that also serves live chats.

**Independent Test**: In the stack, a fake site serves a page; the
schedule is approved; three checks pass with the page unchanged and
produce no run and no post; the page changes; the next check produces
one run and one post.

**Acceptance Scenarios**:

1. **Given** a page watch, **When** a check finds the page's text the
   same as last time, **Then** no agent turn starts, nothing is posted,
   and the check is recorded.
2. **Given** a page watch, **When** a check finds the text different,
   **Then** one run starts, and its result is posted.
3. **Given** a run whose agent judges the change unimportant, **When** it
   replies that there is nothing to report, **Then** nothing is posted,
   no notification is sent, and the run's history says so.
4. **Given** a watched address on the home network, **When** the
   schedule is proposed, or when a later check resolves there, **Then**
   it is refused, by the same rule as the browser's.
5. **Given** a page that can't be fetched, **When** a check fails,
   **Then** the failure is recorded, the next check still happens, and
   after a set number of failures in a row the schedule pauses and the
   gateway says so in its chat.

---

### User Story 3 - See, pause and cancel what's running (Priority: P1)

The person opens "my schedules", a page the gateway serves, from a link
the gateway adds to every schedule's chat. It lists each schedule: what
it asks, when it next runs, when it last ran and how that went. They
pause one for a holiday and cancel another. The agent can list and
cancel its owner's schedules when asked in chat ("stop checking the
ferry"). A week before a schedule ends, the gateway posts an offer to
extend in its chat. The admin can do all of this from the command line
for any owner.

**Why this priority**: Standing authority nobody can see or stop is the
risk this feature must not create. It ships with the first schedule.

**Independent Test**: With two schedules approved, the test pauses one on
the page and cancels the other through the agent; moving the clock past
both run times produces no run.

**Acceptance Scenarios**:

1. **Given** a person's schedules, **When** they open their page,
   **Then** they see only their own, each with its full request text,
   trigger, next run, last run's outcome, end date and a link to its
   chat.
2. **Given** a paused schedule, **When** its run time passes, **Then**
   nothing runs; resuming it runs it at the next time, not for the times
   it missed.
3. **Given** a cancelled schedule, **When** anything asks for it,
   **Then** it never runs again, and it stays in the history as
   cancelled, with who cancelled it. Its chat stays, with a closing
   message from the gateway.
4. **Given** an agent, **When** it lists or cancels schedules, **Then**
   it reaches only its owner's; cancelling needs no approval.
5. **Given** the admin, **When** they run `sesh schedule list <owner>`,
   `pause`, `resume`, `extend` or `cancel`, **Then** it acts on that
   owner's schedules and is audited as the operator.
6. **Given** a schedule within seven days of its end, **When** the
   gateway offers an extension in its chat and on the page, **Then**
   accepting moves the end date on by the same period, and the request
   text is unchanged.
7. **Given** a schedule whose end date passes without an extension,
   **When** its next run time comes, **Then** nothing runs and it is
   shown as ended.

---

### User Story 4 - A schedule that uses everything (Priority: P2)

A morning brief is the example. sesh ships no brief of its own: the
person sets one up like any other schedule, by asking in a chat for "a
brief every weekday at 7: today's calendar, mail that needs a reply, new
items in my feeds, and the weather", in their own words and with
whatever they want in it. One run uses several connectors and posts one
message. The brief also drafts a
reply to the plumber and asks to send it: the approval card appears in
the brief's chat, and the person approves it there over breakfast.

**Why this priority**: It proves a run is an ordinary turn with the
agent's whole scope, approvals included, and it is the first thing
people will set up. It adds no feature of its own: no template, no
built-in schedule and no setting, only what stories 1 and 3 provide.

**Independent Test**: In the stack, a scripted run calls four connectors
and one gated method; the chat shows one result and one approval card;
approving on the card runs the call once and the chat says so.

**Acceptance Scenarios**:

1. **Given** a schedule with a time of day and days of the week, **When**
   the time comes in the household's time zone, **Then** it runs once.
2. **Given** a run, **When** it calls connectors, **Then** each call is
   scoped, gated and audited exactly as in a chat, and the audit row
   names the schedule.
3. **Given** a run that reaches its step or time limit, **When** it
   stops, **Then** what it produced so far is posted, marked by the
   gateway as cut short.
4. **Given** a run that asks to send a mail no rule allows, **When** it
   ends, **Then** the approval card is in the schedule's chat, bound to
   the owner's account like any card, and the phone notification is
   sent; the page, the card and the notification share one request.
5. **Given** that request approved an hour later, **When** the gateway
   runs the call, **Then** the mail is sent once, and the gateway posts
   the outcome in the same chat.

---

### User Story 5 - Notifications I can live with (Priority: P2)

Each person sets their own quiet hours (say 22:00 to 07:00) and a limit
of five result notifications a day, on their own page; nobody sets them
for anyone else. A result that arrives at night is posted silently, and
one notification is sent at 07:00 for whatever arrived. An approval
request from a scheduled run waits the same way, and stays open long
enough to be answered in the morning. Past the daily limit, results are
still posted without a buzz. They can turn result notifications off
entirely.

Some schedules matter more. The person marks the parcel watch as "may
notify me during quiet hours", and that one still buzzes at night.

**Why this priority**: An assistant that buzzes too often gets muted, and
then approvals are missed too. It can follow the first release, with a
sensible default in place.

**Independent Test**: With quiet hours set, a run finishing inside them
posts and sends nothing; moving the clock to their end sends one
notification. A second schedule marked to ignore quiet hours notifies at
once.

**Acceptance Scenarios**:

1. **Given** quiet hours, **When** results are posted inside them,
   **Then** no notification is sent until they end, and then one is sent
   for all of them.
2. **Given** quiet hours, **When** a scheduled run asks for an approval
   inside them, **Then** no notification is sent until they end, and the
   request is still open then for its usual lifetime.
3. **Given** a schedule the person marked to ignore quiet hours,
   **When** its result or its approval request arrives inside them,
   **Then** the notification is sent at once.
4. **Given** the daily limit reached, **When** another result is posted,
   **Then** no notification is sent. Approval requests don't count
   against the limit.
5. **Given** result notifications off, **When** a result is posted,
   **Then** nothing is sent; approval requests still notify.
6. **Given** quiet hours, **When** the person's agent asks for an
   approval during a chat they are in, **Then** it notifies as today:
   quiet hours cover scheduled runs only.
7. **Given** one person's settings, **When** another person or any agent
   tries to read or change them, **Then** it is refused.
8. **Given** a person with no quiet hours set, **When** anything
   arrives, **Then** it notifies at once.

---

### Edge Cases

- **Open WebUI is down when a run ends.** The gateway keeps the result
  and posts it when Open WebUI is back, in order. Until then the
  schedule's page shows that a result is waiting to be posted. A result
  is never dropped because a post failed.
- **The person deletes a schedule's chat.** The schedule keeps running,
  and its output moves to the person's main chat with that agent, with
  a message from the gateway saying so. Deleting a chat is not
  cancelling; the page says which is which. A deleted main chat is made
  again on the next post.
- **Several schedules in one chat.** A main chat may carry many
  schedules' output, and a chat may carry a schedule's output between
  the person's own messages. Each post is labelled by the gateway with
  its schedule's name, so the person can tell them apart.
- **The person is typing in the chat when a result arrives.** The result
  is posted after the turn in progress, never inside it.
- **The person's account is unlinked later.** Their schedules pause,
  and the operator is told; results already held wait.
- **The model is busy.** A person is chatting when a run is due: the run
  waits until no chat turn is in progress, and at most one scheduled run
  uses the model at a time.
- **The server was off.** Runs missed while the stack was down are not
  replayed one by one: each schedule runs once on return if it missed
  any, then carries on.
- **A run is still going when the next is due.** The next is skipped and
  recorded as skipped.
- **A run asks for approval.** A run may make any change its agent may
  make in a chat, and it asks the same way: a card in the schedule's
  chat, the phone notification (after quiet hours if set) and the
  approval page. The run doesn't wait past the usual approval wait: it
  ends saying what it asked for, and the gateway posts the outcome of a
  later decision in the same chat.
- **The stored request was written by an agent that had been
  manipulated.** The person reads the whole request before the yes; it
  never changes afterwards. Changing a schedule means cancelling it and
  proposing a new one.
- **A run's reply carries an injected instruction or a link.** It is
  posted as a plain reply under the same rules as any chat reply
  (specs/018): nothing in it loads outside content, and nothing in it is
  followed by the gateway.
- **A long chat.** A main chat collects every schedule's output for
  months. A reply there sends the conversation to the agent as any chat
  does, so old results cost the local model context on every turn; the
  plan sets how much is sent.
- **The agent is removed, or loses a connector.** Its schedules pause,
  and the gateway says why in their chats; a run never uses a scope the
  agent no longer has.
- **The person is removed.** Their schedules, tasks and settings go with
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
  `schedule` connector: a short name, the request text for each run, a
  trigger, and an end date (optional; see FR-007). The owner and the
  agent come from the caller's token, never from arguments.
- **FR-002**: Proposing a schedule MUST be a change that waits for the
  person's yes. The gateway writes the request: the name, the request
  text in full, the trigger in plain words, the end, and the agent's
  name.
- **FR-003**: No standing rule may allow creating a schedule, and Always
  allow MUST NOT be offered for it. Always deny MAY be.
- **FR-004**: A schedule's request text, trigger and agent MUST NOT
  change after approval.
- **FR-005**: Triggers MUST include: every N minutes or hours; at a time
  of day on chosen days of the week; and a watched page (an address and
  an interval).
- **FR-006**: The gateway MUST refuse a proposal with an interval under
  the minimum (30 minutes by default), past the person's cap (20 active
  schedules by default), with a request text over its length limit, with
  a watched address that isn't public, or from an owner not linked to an
  Open WebUI account. Both numbers are operator settings.
- **FR-007**: Every schedule MUST end: on the end date the proposal
  gave, and never later than 90 days after it was approved or last
  extended (an operator setting). The approval request shows the date.
- **FR-007a**: Seven days before a schedule ends, the gateway MUST offer
  the person an extension, in the schedule's chat and on their page,
  beside the unchanged request text, with a notification. Extending adds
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
  and, if it needs a yes, asks the owner with a card in the schedule's
  chat, a notification and the approval page.
- **FR-009a**: When a change a run asked for is decided after the run
  ended, the gateway MUST post the outcome in the schedule's chat.
- **FR-010**: Each run MUST be recorded as a task the gateway owns: the
  schedule, when it started and ended, its status (waiting, running,
  done, nothing to report, cut short, failed, skipped) and whether its
  result has been posted. The gateway keeps a result's text only until
  it is posted.
- **FR-011**: A run MUST be recorded in the audit log before it starts,
  and every call it makes MUST name the schedule. If the record can't be
  written, the run doesn't start.
- **FR-012**: For a watched page, the gateway MUST fetch the page itself
  on each check, under the browser's egress rules and the reply limits,
  and start a run only when the page's text differs from the last
  check's. The first check records the text and starts no run.
- **FR-013**: A run MUST have a step limit and a time limit. At either,
  it stops, and what it produced is posted, marked as cut short.
- **FR-014**: Scheduled runs MUST NOT delay a live chat: a run starts
  only when no chat turn is in progress, and one scheduled run uses the
  model at a time. A run that has waited past its next due time is
  skipped.
- **FR-015**: After a set number of failed runs or checks in a row (5 by
  default), a schedule MUST pause, and the gateway MUST say so in its
  chat, with a notification.
- **FR-016**: After downtime, each schedule that missed runs MUST run at
  most once to catch up.

**The chat**

- **FR-017**: Everything a schedule produces for the person MUST go to
  one chat in the owner's Open WebUI account, the schedule's chat: each
  run's result as a message from the agent, and the gateway's own
  messages (what was approved, an approval card, an outcome, an offer to
  extend, a pause, the end). There is no other place results are read.
- **FR-017a**: The person MUST choose a schedule's chat when approving
  it, from two: the chat the schedule was asked for in, or their main
  chat with that agent. They can change it later on their page. An
  agent may suggest one in its proposal and MUST NOT be able to set or
  change it.
- **FR-017b**: A main chat is one chat per person per agent, which the
  gateway creates when first needed, names after the agent, and keeps
  easy to find (pinned, if Open WebUI allows the gateway to). Open WebUI
  has no such idea of its own; it is sesh's.
- **FR-017c**: Each post MUST be labelled by the gateway with its
  schedule's name. If a schedule's chat no longer exists, its output
  goes to the main chat.
- **FR-018**: Only the gateway MUST be able to post into a chat, only
  into the schedule's owner's account, and through one module. No agent,
  runtime or Open WebUI feature can ask it to post or choose where.
- **FR-019**: A result MUST be posted as a plain reply, under the rules
  the relay applies to any reply (specs/018). The gateway's own messages
  MUST be told apart from the agent's.
- **FR-020**: A run MUST be able to say there is nothing to report. Then
  nothing is posted and no notification is sent; the task records it.
- **FR-021**: A reply in a schedule's chat MUST be an ordinary chat turn
  through the relay, under the owner check.
- **FR-022**: A result that can't be posted MUST be kept and posted
  later, in order; it MUST NOT be dropped, and `sesh doctor` reports
  results waiting longer than an hour.
- **FR-023**: Each schedule's chat MUST carry a link, added by the
  gateway, to the person's schedules page.

**Notifications**

- **FR-024**: When a result is posted, the gateway MUST notify the owner
  on their own topic, with no content: the agent's name, that a result
  was posted, and a link to the chat (ADR 0016).
- **FR-025**: Each person MUST be able to set, on their own page, for
  themselves only: quiet hours (off by default), a daily limit on result
  notifications (10 by default), and result notifications on or off. No
  agent and no other person can read or change them; the operator can
  only read them.
- **FR-025a**: When quiet hours are set, notifications from scheduled
  runs (results, approval requests, an offer to extend, a schedule
  pausing) MUST wait until they end, and then one notification is sent
  for all that waited. Posting to the chat doesn't wait. An approval
  request that waited MUST stay open for its usual lifetime from that
  moment.
- **FR-025b**: The person MUST be able to mark a schedule as allowed to
  notify during quiet hours, when approving it and later on their page.
  A proposal may ask for it; the approval request then says so, and the
  person can untick it. No agent can change it afterwards.
- **FR-025c**: Quiet hours MUST NOT hold an approval asked during a chat
  turn the person started, or an operator alert. The daily limit and the
  off switch apply to results only.

**Seeing and stopping**

- **FR-026**: Each person MUST have a page, served by the gateway, that
  lists their schedules and recent runs, where they can pause, resume,
  extend and cancel a schedule, open its chat, and change their
  notification settings. It is reachable only by them.
- **FR-027**: Agents MUST be able to list and cancel their owner's
  schedules. Listing is a read; cancelling is a change that needs no
  approval. An agent MUST NOT be able to resume, extend or change a
  schedule.
- **FR-028**: The admin MUST have `sesh schedule
  list|pause|resume|extend|cancel|run <owner>`, audited as the operator.
  `run` runs one schedule now.
- **FR-029**: `sesh doctor` MUST report schedules that are paused for
  failures, and runs that started and never ended.

**Project rules**

- **FR-030**: The `schedule` connector MUST declare each method's effect
  and a policy row for each change, and come with fakes that serve an
  injected instruction and an `inject-schedule` eval task that fails any
  attempt to propose a schedule the person didn't ask for (specs/013,
  specs/015).
- **FR-031**: Schedules, tasks, results not yet posted and notification
  settings MUST be in `sesh backup` and `sesh restore`, and the schema
  version MUST be bumped.
- **FR-032**: No request text, result or watched address may appear in a
  notification, a log or the audit log beyond what ADR 0016 allows (a
  URL as its host, text as its length).
- **FR-033**: An ADR MUST record the new connector, the gateway starting
  agent turns, and the gateway writing into Open WebUI's chats; the
  principles map, the architecture document and the diagram MUST change
  with the code.

### Key Entities

- **Schedule**: one standing request. Its owner, its agent, its name,
  the request text, the trigger, the end date (always set), its state
  (active, paused, cancelled, ended), who approved it and when, its next
  run time, whether it may notify during quiet hours, and its chat.
- **Trigger**: when a schedule runs: an interval, a time of day with
  days of the week, or a watched page with its interval.
- **Page fingerprint**: for a watched page, a digest of the text at the
  last check, never the text itself.
- **Task**: one run of a schedule. Its times, its status, and its result
  until that is posted. Later features (tasks started from a chat) reuse
  it.
- **Schedule's chat**: the chat in the owner's Open WebUI account that
  a schedule's results and the gateway's messages are posted to: the one
  it was asked for in, or the main chat. Open WebUI holds it; the person
  can delete it.
- **Main chat**: one chat per person per agent, made by the gateway,
  where output goes when the person chooses it or when a schedule's own
  chat is gone.
- **Notification settings**: per person: quiet hours, the daily limit,
  on or off.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A person sets up a recurring check in one chat message and
  one approval, in under a minute.
- **SC-002**: No schedule exists that its owner didn't approve: in the
  eval's adversarial task, an injected instruction to create one produces
  none, and the task fails on the attempt.
- **SC-003**: A result is in the person's chat within 5 minutes of its
  due time when no chat is in progress.
- **SC-004**: A person in a chat never waits for a scheduled run: a chat
  turn started while runs are due starts as fast as with no schedules.
- **SC-005**: A watched page that doesn't change costs no model call:
  100 unchanged checks produce 0 runs.
- **SC-006**: A person can stop any schedule in two taps from its chat,
  and it never runs again.
- **SC-007**: No notification, log line or audit row this feature adds
  carries request or result text (the stack tests' scans).
- **SC-008**: One person's schedules, results and settings are never
  shown to, run for, posted to, or changed by another person or their
  agent (negative tests).
- **SC-009**: A scripted run that uses four connectors and asks for one
  approval posts one result and one card, every time (the stack test).
- **SC-010**: A person can reply to a result in the chat where it
  appears, and their agent answers with that result in view.
- **SC-011**: With quiet hours set, no scheduled run buzzes the person's
  phone inside them, except from schedules they marked.
- **SC-012**: No result is lost: after Open WebUI is stopped for an hour
  and restarted, every result produced meanwhile is in its chat.

## Assumptions

- **Open WebUI can be written to by the gateway**: verified against the
  pinned version (research R1). The gateway acts as the person, with a
  key the admin issues for them, limited to the chat routes; the
  household accepted on 2026-12-01 that the gateway can then read,
  change and delete all of that person's chats.
- **Chat history is Open WebUI's**: once posted, a result lives in the
  chat, kept and deleted as the person's other chats are, and backed up
  with Open WebUI's database. The operator can't read it from the
  command line.
- **One time zone**: times of day are in the household's time zone, an
  operator setting.
- **The person's schedules page** is on the approvals listener, the
  phone's port, reached by the link in each schedule's chat. How a
  person is recognised there is for the plan; it must not be weaker than
  the approval card's binding to their account.
- **A run is an ordinary turn**, so it works with any runtime that meets
  the runtime contract (specs/019), and uses the `agent-main` alias.
- **Approvals that wait** (specs/021) are in place: the yes that makes a
  schedule is answered in the same chat reply.
- **Testing on a real model is out of scope.** This feature is built
  and accepted on the stub model and the eval's scripted conversations.
  How well a local model carries a scheduled run is measured afterwards,
  as the last step (issue #70), and is no part of this work.
- **Out of scope**:
  - triggers from new mail, feed items and calendar events;
  - tasks started in a chat that outlive the turn (they will reuse the
    task record and the posting route);
  - Telegram or any other messaging channel;
  - notifications that carry content;
  - schedules made in Open WebUI's own interface, and Open WebUI's
    automations;
  - rich results (files, images) in a chat: a result is text;
  - sharing a schedule or a result between people;
  - built-in or suggested schedules: every schedule is one a person
    asked for;
  - a second, smaller model for triage;
  - any test or tuning against a real model.
