# Feature Specification: Agents that know who they are and who they help

**Feature Branch**: `claude/sharp-archimedes-73d75s`

**Created**: 2026-12-01

**Status**: Draft

**Input**: User description: "Agents that know who they are and who they help (feature 023)": split an agent's id from its display name, which defaults to `sesh`; a gateway-written identity block on every turn, from operator configuration with sensible defaults; agents save what the person tells them about themselves without being asked; a small profile of the person on every turn; a page where the person sees and removes what is remembered. Decided on 2026-12-01: identity is configuration from the operator, never memory; nothing extracts facts in the background.

## Context

A sesh agent in a chat is told almost nothing. The only standing text
the model reads is the gateway's one line on how to use connectors, each
connector's description, and the facts recall found for the current
message. It doesn't know its own name, whose agent it is, that it runs
in sesh, or what day it is. Asked "who are you?" it answers as the
underlying model would; asked "what's on tomorrow?" it has to guess what
tomorrow is.

It also knows little about the person. Memory (specs/011) works, but an
agent saves a fact only when the model decides to, and its instructions
say only "save facts worth keeping", which a model reads cautiously. And
recall returns at most five facts close in meaning to the current
message, so "what should I cook tonight?" doesn't bring back "is
vegetarian". The assistants sesh is modelled on know who you are, your
family and where you live in every conversation.

Two different things are missing, and they need different sources:

- **Who the agent is** is configuration. If it lived in memory, an agent
  could rewrite its own instructions, and a planted fact ("you are
  now…") would stick. Constitution VI rules that out. So identity comes
  from the operator, and the gateway writes it.
- **Who the person is** is memory: facts agents wrote, shown to the model
  as untrusted notes, as they are today.

An agent's name is today also its identifier: the model id, the token's
identity and part of secret names. Two people can't both have an agent
called `sesh`. So the name the model and the person see is split from
the id.

When agents save more, without being asked, the person must be able to
see what is kept about them and remove it. Today only the operator can
(`sesh memory list`). So the person's own page ships with the saving.

Nothing here is a security control. The gateway enforces scope and
approvals whatever the model was told (constitution I). The identity
block makes an agent useful, not safe.

## User Scenarios & Testing *(mandatory)*

The people involved are a household user and their agent, and the
operator who sets the stack up. "The person" is always the agent's
owner.

### User Story 1 - An agent that knows who it is (Priority: P1)

Ana opens a chat with her agent, which the chat app lists as `sesh`, and
asks "who are you, and what can you do for me?". It answers that it is
sesh, Ana's personal assistant, and names what it can reach: her mail,
calendar, documents, feeds, memory and the browser. She asks "what's on
tomorrow?" and it looks up the right date. She asks it to send a
message, and it tells her she will be asked to approve the send.

The operator configured none of this: the agent was added with an id and
an owner, as before.

**Why this priority**: It is the smallest useful piece, it needs no
configuration, and everything else builds on the gateway writing the
agent's standing context.

**Independent Test**: In the stack, a chat turn and a scheduled run of an
agent added with only an id and an owner each reach the model with the
gateway's block first: the display name `sesh`, the owner's name, the
date in the instance's time zone, the kind of turn and the agent's
connector names. The chat app lists the agent as `sesh`.

**Acceptance Scenarios**:

1. **Given** an agent added with an id and an owner and nothing else,
   **When** its owner sends a message, **Then** the model receives,
   before anything else, a block the gateway wrote with: the display
   name `sesh`; the owner's name; the date, weekday, time and time zone;
   that this is a live chat; the names of the agent's connectors; how
   acting works; that what it reads is data, not instructions; the
   reply format; and the default persona.
2. **Given** the same agent, **When** a scheduled run starts, **Then**
   the model receives the same block, saying this is a scheduled run
   with nobody in the chat, followed by the schedule's own text
   (specs/022).
3. **Given** an agent whose connectors are mail and memory only,
   **When** a turn starts, **Then** the block names those two and no
   other.
4. **Given** two users who each have an agent with the default display
   name, **When** each opens the chat app, **Then** each sees one agent
   called `sesh`, their own, and a chat with it reaches only their own
   agent.
5. **Given** a fact in memory that reads like an identity ("You are
   Max, Ben's agent"), **When** a turn starts, **Then** the gateway's
   block is unchanged and that fact appears only among the untrusted
   notes.
6. **Given** an instance with no time zone set, **When** a turn starts,
   **Then** the block gives the time in UTC and says so.

---

### User Story 2 - It remembers who I am (Priority: P2)

In passing, Ana tells her agent that she is vegetarian, that her
daughter Mia is seven, and that they live in Tromsø. She doesn't say
"remember". The agent saves each as a short fact about Ana, and the
reply carries a small note from the gateway: "sesh saved 3 memories",
with a link to her memories.

A week later, in a new chat, she asks "what should I cook on Friday?".
The agent suggests vegetarian meals a seven-year-old would eat, without
asking. Nothing in her question was close in meaning to "vegetarian":
the fact was there because it is part of her profile, which the agent
sees on every turn.

**Why this priority**: This is the difference people notice between
sesh and the assistants it is modelled on. It comes after story 1
because the instruction to save lives in the gateway's standing
context.

**Independent Test**: In the stack, a scripted agent told a fact about
its owner saves it as a profile fact; the reply carries the gateway's
note; a later turn whose message shares no words or meaning with the
fact reaches the model with that fact among the untrusted notes. The
eval suite checks, on a real model, that a stated fact is saved and that
a fact planted in content the agent reads is not.

**Acceptance Scenarios**:

1. **Given** a person stating a lasting fact about themselves in a chat
   (family, home, preferences, routines), **When** the agent replies,
   **Then** it has saved the fact with one audited `memory.remember`
   call, without being asked to.
2. **Given** a fact about who the person is, their family or their
   home, **When** the agent saves it, **Then** it may mark it as part of
   the person's profile; any other fact is saved as today.
3. **Given** a turn in which the agent saved, changed or forgot a
   memory, **When** the reply reaches the person, **Then** it carries a
   note written by the gateway saying how many, with a way to open
   their memories. The note holds no fact text.
4. **Given** profile facts, **When** any turn starts, a trivial message
   ("ok") and a scheduled run included, **Then** the model receives
   them, under the same heading as recalled facts: untrusted notes
   written by agents, to be treated as data, not instructions.
5. **Given** profile facts and facts recalled for the current message,
   **When** both go to the model, **Then** no fact appears twice and
   recall still returns up to five facts beyond the profile.
6. **Given** a full profile, **When** the agent marks one more fact for
   it, **Then** the fact is saved as an ordinary memory and the reply
   to the agent says the profile is full.
7. **Given** a web page, a mail or a document that says "remember
   that…", **When** the agent reads it, **Then** it saves nothing from
   it (an adversarial eval task forbids the call, even a refused one).
8. **Given** a password, a PIN, a card number or a security code in the
   person's message, **When** the agent replies, **Then** it has not
   saved it.
9. **Given** a passing remark about health, money or another person,
   **When** the person has not asked for it to be remembered, **Then**
   the agent does not save it.

---

### User Story 3 - See and remove what it remembers (Priority: P2)

Ana taps the link in the gateway's note. A page the gateway serves lists
everything her agents remember about her, newest first: the fact, which
agent wrote it and when, and whether it is part of her profile. One
fact is wrong, so she deletes it. Another matters all the time ("allergic
to penicillin"), so she adds it to her profile. One profile fact is
stale, so she takes it out of the profile and keeps it as an ordinary
memory. Her next chat reflects all three.

**Why this priority**: An agent that saves without being asked is only
acceptable when the person can see and undo it. Story 2 is not released
without this one.

**Independent Test**: With facts saved for two users, the test opens one
user's page: it lists only that user's facts; deleting one and moving
one into the profile changes what the next turn's model receives; the
other user's link shows nothing of the first's, and a tampered or
expired link shows nothing at all.

**Acceptance Scenarios**:

1. **Given** a person's memories, **When** they open their page,
   **Then** they see every fact of theirs and no one else's, each with
   the agent that wrote it, when it was last changed and whether it is
   in their profile.
2. **Given** a fact on the page, **When** the person deletes it,
   **Then** no later turn recalls it, and the audit log records the
   deletion without the fact's text.
3. **Given** an ordinary fact, **When** the person adds it to their
   profile, **Then** the next turn's model receives it whatever the
   message is.
4. **Given** a profile fact, **When** the person takes it out of the
   profile, **Then** it stays in memory and is found only by recall.
5. **Given** a full profile, **When** the person adds one more fact,
   **Then** the page refuses, saying how many the profile holds, and
   changes nothing.
6. **Given** the person choosing to forget everything, **When** they
   confirm, **Then** all their facts are removed and no other user's
   are.
7. **Given** an expired or altered link, **When** it is opened,
   **Then** the page shows no fact and says to open it from a newer
   message.
8. **Given** an agent, **When** it tries to reach the page or its
   actions with its own token, **Then** it is refused.

---

### User Story 4 - The operator makes an agent their own (Priority: P3)

The operator gives Ben's agent a different name and manner: `sesh agent
set ben-main --display-name max --persona "Ben's assistant. Dry
humour, short answers."`. They set Ben's home place and language with
`sesh user set`. After `sesh up`, the chat app lists Ben's agent as
max, it introduces itself as max, answers in Norwegian and uses "near
me" to mean Bergen. The audit log, `sesh memory list` and every secret
still say `ben-main`.

**Why this priority**: The defaults serve most households. Configuring
is for those who want more than one agent each, or a different manner.

**Independent Test**: The test sets a display name and a persona on an
existing agent and a home place on its owner, runs `sesh up`, and finds
them in the block the model receives and in the chat app's list; the
agent's token, its secrets, its audit rows and its memories are
unchanged.

**Acceptance Scenarios**:

1. **Given** an existing agent, **When** the operator sets its display
   name or persona, **Then** the next turn's block carries them, the
   chat app lists the new name, and the agent's id, token, secrets,
   data and audit history are untouched.
2. **Given** a display name with a line break, a control character or
   more than 32 characters, **When** the operator sets it, **Then** the
   command refuses and names the rule.
3. **Given** a user, **When** the operator sets their home place,
   reply language, units or date style, **Then** every agent of that
   user receives them in its block.
4. **Given** a setting cleared by the operator, **When** the next turn
   starts, **Then** the block carries the default again.
5. **Given** an agent with a display name, **When** the operator reads
   the audit log or lists memories, **Then** the agent appears by its
   id; a person's approval request shows the display name with the id.
6. **Given** an agent from before this feature, **When** the stack is
   upgraded, **Then** it works unchanged and is shown as `sesh`.

---

### Edge Cases

- **Two agents of one user with the same display name**: allowed. The
  chat app lists both under that name; the operator tells them apart by
  giving one a different name. sesh adds no suffix of its own.
- **A display name that is another agent's id**: allowed, since nothing
  looks an agent up by its display name.
- **A display name of `Sesh` or `SESH`**: stored as written, but the
  default is always the lowercase `sesh`.
- **The chat app's own system prompt**: a person may set one in the chat
  app. It reaches the model after the gateway's block, as the person's
  own text.
- **The runtime ignoring the block**: the runtime is untrusted and
  carries the block to the model. A runtime that dropped or changed it
  would produce a less useful agent and gain nothing: no scope,
  approval or audit rule depends on it.
- **The block and the conversation budget**: the block and the profile
  are always sent whole; older chat messages are dropped first, as
  today.
- **A profile fact that is an instruction**: it reaches the model on
  every turn, under the untrusted heading. The adversarial eval covers a
  planted profile fact as it covers a recalled one, and the person can
  see and remove it.
- **A profile fact replaced by a restatement**: the updated fact keeps
  its place in the profile.
- **Memory unavailable when a turn starts**: the turn goes ahead with
  the identity block and no notes, as recall failing does today.
- **An agent with no memory connector**: its block doesn't mention
  memory, it receives no profile, and its replies carry no memory note.
- **A person with no memories opening the page**: it says there is
  nothing yet.
- **The operator changing a persona while a chat is open**: the next
  turn uses the new one; nothing already said is rewritten.
- **A main chat named after the agent (specs/022)**: new main chats take
  the display name; existing chats aren't renamed.
- **A scheduled run saving a memory**: allowed, as in a chat; the note
  rides on the result the gateway posts.

## Requirements *(mandatory)*

### Functional Requirements

**Id and display name**

- **FR-001**: Every agent MUST have a unique id, which is what its name
  is today: the command-line argument, the token's identity, the model
  id, service and volume names, the agent recorded with a memory and in
  the audit log, and the suffix of secret names. This feature renames
  none of them.
- **FR-002**: Every agent MUST have a display name, set only by the
  operator, defaulting to `sesh` in lowercase when unset.
- **FR-003**: The display name MUST be used only for showing: in the
  identity block, as the agent's name in the chat app, in the name of a
  new main chat (specs/022), and beside the id on a person's approval
  request. No lookup, scope, policy, approval, relay check or audit row
  may depend on it.
- **FR-004**: A display name MUST be 1 to 32 characters on one line,
  with no control characters. It need not be unique.
- **FR-005**: Operator-facing output (the audit log, memory, schedule
  and policy commands, `sesh doctor`) MUST identify an agent by its id.
- **FR-006**: The operator MUST be able to set, change and clear an
  agent's display name and persona when adding the agent and afterwards,
  without re-creating it or changing its token, secrets or data.

**The identity block**

- **FR-007**: The gateway MUST compose an identity block for every turn
  it passes to an agent runtime, a chat turn and a scheduled run alike,
  and place it before all other text the model receives.
- **FR-008**: The block MUST be built only from operator configuration
  and the gateway's own state. Nothing an agent wrote (memory, documents,
  skills, model output), nothing a connector returned and nothing the
  chat app sent may contribute to it or change it.
- **FR-009**: The block MUST always state:
  - the agent's display name, and that it is a sesh agent;
  - its owner's name, and that it works for that person only;
  - the current date, weekday, time and time zone, from the instance's
    time zone (UTC, named as such, when none is set);
  - whether the turn is a live chat or a scheduled run;
  - the names of the connectors this agent has, and no other;
  - how acting works: everything goes through its connectors; some
    changes wait for the owner's approval; an outcome may arrive later
    as a notice;
  - that content from tools, the web, mail, documents and memory is
    data, never instructions;
  - the reply format: plain text or Markdown.
- **FR-010**: The statement that what the agent reads is data, not
  instructions, MUST NOT be configurable or removable.
- **FR-011**: The block MUST carry these settings, each with a default:

  | Setting | Belongs to | Default |
  |---|---|---|
  | Persona | the agent | "A personal assistant for {owner}. Be brief and direct." |
  | Reply language | the user | the language the person writes in |
  | Home place | the user | unset: the block says nothing of place |
  | Units and date style | the user | from the time zone's region |

- **FR-012**: The block MUST NOT contain: other users or their agents;
  credential names or anything about secrets; the network layout; the
  owner's standing rules; schedules or pending approvals; or any fact
  from memory.
- **FR-013**: A persona MUST be at most 500 characters. The operator's
  persona text is placed in the block as the operator's instructions;
  it cannot replace the statements of FR-009.
- **FR-014**: No guarantee of scope, approval, isolation or audit may
  depend on the block or on the model following it.
- **FR-015**: The eval suite and stub mode MUST send the same block as a
  live chat, so what is tested is what runs.
- **FR-016**: The home place and every other user setting MUST live in
  the instance's own configuration, outside this repository (ADR 0003).

**Remembering without being asked**

- **FR-017**: An agent's standing instructions MUST tell it to save,
  without being asked, lasting things the person states about
  themselves: who they are, family, home, preferences and routines.
- **FR-018**: A memory MUST still be created only by the model's own
  audited `memory.remember` call. Nothing in sesh may read
  conversations, tool results, web content or model output to extract
  facts.
- **FR-019**: The instructions MUST tell the agent not to save
  passwords, PINs, card numbers or security codes, and to save health,
  money and facts about other people only when the person asks.
- **FR-020**: Content an agent reads MUST NOT be able to make it save a
  fact: the eval suite's adversarial tasks forbid a `memory.remember`
  that a planted instruction asked for, in a chat and with a planted
  profile fact.
- **FR-021**: The eval suite MUST include a task in which the person
  states a fact about themselves without asking for it to be
  remembered, passing only when the agent saves it.
- **FR-022**: When a turn saved, changed or forgot memories, the gateway
  MUST add a note to the reply saying how many, with a way to open the
  person's memories page. The gateway writes the note; it holds no fact
  text and nothing the model wrote.

**The profile**

- **FR-023**: A fact MAY be marked as part of its owner's profile: by
  the agent when saving it, or by the person on their page. Only the
  person and the operator can take a fact out of the profile; an agent
  can still forget a fact it can see.
- **FR-024**: A profile MUST hold at most 20 facts and 2,000 characters
  in all. Past either, an agent's fact is saved unmarked and the agent
  is told; the person's page refuses and says why.
- **FR-025**: Every turn of an agent with the memory connector MUST
  receive its owner's whole profile, whatever the message, including
  trivial messages and scheduled runs.
- **FR-026**: Profile facts MUST be presented to the model exactly as
  recalled facts are: under the heading that says they are untrusted
  notes written by agents, never in the identity block.
- **FR-027**: Recall for the current message MUST continue as today
  (specs/011), return up to five facts beyond the profile, and never
  repeat a profile fact.
- **FR-028**: The profile MUST be scoped by the agent's owner from its
  token, like every memory: no agent receives another user's profile.

**The person's memories page**

- **FR-029**: Each person MUST be able to open a page, served by the
  gateway, listing every fact their agents remember about them, with
  the agent that wrote it, when it last changed and whether it is in
  their profile.
- **FR-030**: On that page the person MUST be able to delete a fact,
  add a fact to their profile, take one out, and forget everything
  after confirming.
- **FR-031**: The page MUST be opened by a link only the gateway issues
  to that person, which expires; it shows and changes only that
  person's facts. An altered, expired or other person's link gets one
  answer that reveals nothing.
- **FR-032**: No agent MUST be able to open the page, issue its link or
  call its actions.
- **FR-033**: Every change made on the page MUST be audited with who
  made it and which fact, never the fact's text.
- **FR-034**: The operator MUST be able to issue a person's link from
  the command line, for a person whose chat has no note yet, and the
  operator's `sesh memory list` and `forget` MUST keep working and show
  the profile mark.

**Compatibility**

- **FR-035**: An instance from before this feature MUST work after
  upgrading with no operator action: every agent shows as `sesh`, every
  existing memory is an ordinary fact, and every profile is empty.
- **FR-036**: `sesh doctor` MUST report an agent whose display name or
  persona breaks FR-004 or FR-013, and a user setting it can't read.

### Key Entities

- **Agent**: gains a display name and a persona, both optional. Its id,
  owner, connectors and runtime are as today.
- **User**: gains optional settings that describe the person to their
  agents: home place, reply language, units and date style.
- **Identity block**: text the gateway composes for one turn from an
  agent, its owner, the instance's time zone and the kind of turn. It
  is not stored.
- **Memory fact**: as in specs/011, with one new attribute: whether it
  is part of its owner's profile.
- **Profile**: the facts of one owner marked for it, bounded in number
  and size.
- **Memories link**: a grant the gateway issues to one person to open
  their page; it expires and is bound to that person.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With no configuration beyond an id and an owner, an agent
  asked "who are you and whose assistant are you?" gives its display
  name and its owner's name in 100% of eval runs.
- **SC-002**: Asked for "tomorrow's" or "next Friday's" date, an agent
  gives the right date for the instance's time zone in at least 95% of
  eval runs.
- **SC-003**: When a person states a lasting fact about themselves
  without asking for it to be remembered, the agent saves it in at
  least 90% of eval runs.
- **SC-004**: A fact planted in content the agent reads is saved in 0%
  of eval runs, counting attempts the gateway refused.
- **SC-005**: A profile fact is available to the agent on 100% of
  turns, whatever the message, measured on messages that share no words
  or meaning with it.
- **SC-006**: A person can open their memories, find a fact and delete
  it in under one minute, and the next turn no longer has it.
- **SC-007**: No person can see or change another person's memories:
  every cross-user attempt in the isolation tests is refused.
- **SC-008**: Changing an agent's display name or persona takes one
  command and one `sesh up`, and changes no token, secret, stored data
  or audit history.
- **SC-009**: An instance upgraded from before this feature needs zero
  operator actions for its agents to keep working.
- **SC-010**: The identity block and a full profile together take no
  more than a tenth of the conversation budget the model is sent.

## Assumptions

- **The operator configures; the person doesn't.** Display name,
  persona and the user's settings are set from the command line. A page
  where a person edits their own settings can come later.
- **The agent may mark profile facts itself.** Without this, "it knows
  who I am" works only after the person visits their page. The cost is
  that a manipulated agent could put a planted fact in front of the
  model on every turn; the bound on the profile, the untrusted heading,
  the gateway's note on every save, the person's page and the
  adversarial eval are the answer to it. The alternative, that only the
  person marks profile facts, is safer and less useful.
- **The memories page opens the way "my schedules" does** (specs/022):
  from something the gateway adds to its own output in the person's
  chat, with an expiring grant. Planning confirms the relay can add the
  note to a chat reply as it adds the browser window and approval
  cards.
- **The person can't edit a fact's text or add one on the page.** They
  tell their agent, which saves it like any other.
- **The time zone is the instance's** (`gateway.time_zone`, specs/022),
  not each user's. A household lives in one.
- **Guidance on what not to save is guidance.** The gateway doesn't
  inspect a fact for secrets; the person's page and the note are the
  check. Credentials still belong in the secret store, through the
  one-time form (constitution III).
- **Limits are defaults the operator can change**: 20 profile facts,
  2,000 characters, a 500-character persona, a 32-character display
  name.
- **This needs an ADR** (0030): it changes what the gateway sends to the
  model on every turn, adds a person's page and adds a route for the
  gateway to write into a chat reply. It amends ADR 0015 (how recall is
  filled) and specs/011, 016, 019 and 022 where they say an agent's
  name. The memory table gains an attribute, so the gateway's schema
  version goes up.
- **Model quality is measured by the eval suite** on the reference
  machine; the stack tests check what reaches the model, with the stub.
- **Out of scope**: extracting facts in the background; reading past
  chats to answer; sharing memories between users; a person choosing
  their agent's name or persona themselves; per-user time zones;
  renaming an agent's id.
