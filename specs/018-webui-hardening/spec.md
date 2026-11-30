# Feature Specification: Open WebUI hardening

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Open WebUI hardening, as the first step toward Open WebUI being sesh's primary interface. (1) The gateway's chat relay forwards every SSE event from the agent runtime unchanged, so an untrusted runtime can put any Open WebUI event (embeds/iframes of any URL, notifications, files, sources, status, message replacement) into a person's chat. The relay must drop every `event` the runtime sends and pass on only events the gateway itself writes (today: the live browser embed). (2) Open WebUI v0.13.5 ships agent features that are on by default and give models or users a way around the gateway (constitution II): MCP/OpenAPI tool servers, code execution and the code interpreter, plus Open Terminal / Terminals / machines over SSH / Tether, Python Tools and Functions, and Channels (off by default, shared between people, against IV). Pin each off explicitly and add a `sesh doctor` check that they stay off; Automations are a later decision and stay off for now. Identify the exact switches for terminals, machines and Tether in the 0.13.5 source. (3) Find out whether Open WebUI renders markdown images (and links) from a model's reply, which would let an injected instruction exfiltrate private data through the person's browser; if it does, strip or neutralise outside image URLs, or block them with a content-security policy. Later features move approvals into Open WebUI and add runtime evals and an Agents SDK runtime; this feature must not depend on them. Every guarantee gets a negative test."

## Context

Open WebUI is to become sesh's primary interface: the place each person
chats with their agents and, with the approval card of specs/015,
approves what those agents do. ntfy stays as the doorbell for when the
person isn't in a chat: both reach the same request, and the first answer
decides. Before anything with authority is shown there, three gaps
found while planning that move have to close.

1. **The agent can write into the chat's interface, not only its text.**
   An agent runtime's reply reaches Open WebUI through the gateway's chat
   relay. Open WebUI acts on any *event* in that reply: it can embed a
   web page in the message, attach files, add sources, show a pop-up
   notification, set status lines, or rewrite the message. The relay
   passes every such event through, so an agent manipulated by content it
   read can put a page of an attacker's choosing into a person's chat.
   Only the gateway should be able to do that (constitution I).
2. **Open WebUI has its own ways out.** Open WebUI v0.13.5 can connect
   tool servers, run code, attach shells and whole computers (Open
   Terminal, Terminals, machines over SSH, the local machine), reach a
   person's own computer through its Tether desktop app, run plugin code
   stored in its database (Tools, Functions), schedule automated chats,
   and host channels shared between people. sesh's configuration turns
   off signup, Open WebUI's memory and admin chat access, but not these.
   Several are on by default. Each is a route to resources that doesn't
   go through the gateway (constitution II), unreviewed code
   (constitution VI), or a space shared between people (constitution IV).
3. **A reply's images load from anywhere.** Open WebUI v0.13.5 renders
   markdown images in a reply from any address (its message renderer
   passes `allowExternal` for every image). An injected instruction can
   make an agent write an image whose address carries private data; the
   person's browser then sends that data to the attacker as soon as the
   message is shown, with no click. Links are also rendered, but need a
   click.

Not everything Open WebUI offers is a risk. Its **skills** are text
(instructions plus supporting files, never run as scripts). A skill a
person writes is their own instruction to their own agent, like typing it
into the chat, and stays allowed. The risk is the *model* writing them:
Open WebUI also gives the model built-in tools to create and update
skills, so an agent steered by content it read could write instructions
that later chats follow (constitution VI). Those built-in tools, and
skill sharing between people (constitution IV), are what this feature
turns off.

## User Scenarios & Testing *(mandatory)*

The people involved are the household's users, who chat with their
agents in Open WebUI, and the admin, who runs `sesh up` and `sesh doctor`.

### User Story 1 - Only the gateway decorates a chat (Priority: P1)

A person chats with their agent. Whatever the agent's runtime sends, the
person sees only the reply's text plus what the gateway itself adds,
today the live browser window. If the runtime tries to embed a page,
attach a file, add sources, show a notification, set status lines,
rewrite the message or draw anything that looks like an approval, none
of it appears.

**Why this priority**: The later approvals feature puts the decision
that bounds every side effect (constitution V) inside the chat. That is
safe only if nothing but the gateway can put interactive content there.
This is also a gap today: the live browser window is the only thing the
gateway adds, but any runtime can add its own.

**Independent Test**: In the stack, a runtime scripted to emit each kind
of event, mixed with ordinary text, is chatted with through the relay.
The person's stream holds the text and no runtime event. With the agent's
browser in use, the gateway's live window still appears exactly once.

**Acceptance Scenarios**:

1. **Given** a runtime whose reply includes an embed of an outside page,
   **When** the owner chats with it, **Then** the reply reaches Open
   WebUI without the embed, and the message shows no embedded page.
2. **Given** a runtime whose reply includes a notification, a file, a
   source, a status line or a message replacement, **When** the owner
   chats, **Then** none of them reaches Open WebUI, and the reply's text
   does.
3. **Given** a runtime whose reply imitates the gateway's own live
   window or an approval page (an embed pointing at the gateway's
   address), **When** the owner chats, **Then** it is dropped like any
   other runtime event.
4. **Given** the agent's browser is used during the reply, **When** the
   owner chats, **Then** the gateway's live window is added as today,
   once.
5. **Given** a runtime sends an event split across several chunks of the
   stream, or an event with no text around it, **When** the owner chats,
   **Then** it is still dropped and the rest of the reply arrives intact.
6. **Given** a runtime whose reply carries anything besides plain text
   that Open WebUI acts on (tool calls, which Open WebUI would run with
   its own tools; a switch to another model; generated images; link
   annotations shown as sources), **When** the owner chats, **Then** none
   of it reaches Open WebUI.
7. **Given** any runtime event is dropped, **When** the admin reads the
   audit log, **Then** it records that the agent's reply carried a
   dropped event, with its type and no content.

---

### User Story 2 - Open WebUI has no way out of its own (Priority: P1)

The admin runs `sesh up`, and Open WebUI comes up with every feature that
could reach resources around the gateway, run code, or share a space
between people switched off. If anyone switches one back on, or adds a
tool server, a computer or a plugin through the admin settings, `sesh
doctor` fails and names it.

**Why this priority**: As the primary interface, Open WebUI is where
people spend their time and where approvals will be decided. Constitution
II says every allowance is declared in operator configuration; today
these are allowances by default.

**Independent Test**: After `sesh up`, the admin's view of Open WebUI
offers no tool servers, code execution, terminals or machines, channels
or automations, and `sesh doctor` passes. Turning any one of them on (in
the environment, or by adding one in the admin settings) makes `sesh
doctor` fail with a message naming it.

**Acceptance Scenarios**:

1. **Given** a fresh `sesh up`, **When** a person opens a chat, **Then**
   no tool, code execution, code interpreter, terminal or machine is
   offered, and no channel or automation page is available.
2. **Given** a running stack, **When** the admin runs `sesh doctor`,
   **Then** a check reports each pinned feature as off, and passes.
3. **Given** the admin adds a tool server, a machine or terminal
   connection or a Tool through Open WebUI's admin settings (Functions
   can't be added or run while they're off), **When** they run `sesh
   doctor`, **Then** the check fails and names what was added.
4. **Given** a pinned switch is turned back on in Open WebUI's
   environment, **When** the admin runs `sesh doctor`, **Then** the
   check fails and names the switch.
5. **Given** a person connects Open WebUI's Tether desktop app, **When**
   they chat, **Then** no tool or terminal from their computer is
   offered (their own models may be; see Assumptions).
6. **Given** a person writes a skill for their own agent, **When** they
   use it in a chat, **Then** its instructions reach the agent, and no
   other person can see or use it.
7. **Given** any chat with an agent or `agent-main`, **When** the model
   replies, **Then** it has been offered no tool that creates or changes
   a skill, and no skill was created or changed by it.
8. **Given** Open WebUI offers tools of its own in a chat request to an
   agent, **When** the request passes the relay, **Then** the agent's
   runtime receives none of them, and Open WebUI runs no tool on the
   agent's behalf.

---

### User Story 3 - A reply can't leak data through an image (Priority: P1)

An agent, manipulated by an email it read, writes a reply containing an
image whose address carries the person's private data. The person opens
the chat. Their browser does not contact that address. Images the
gateway itself serves, and Open WebUI's own images, still show.

**Why this priority**: It is a working exfiltration path today, and it
needs no click: showing the message is enough. It bypasses every
gateway guarantee, because the person's browser makes the request.

**Independent Test**: In the stack, a runtime scripted to reply with an
outside image, whose address points at a canary inside the test network,
is chatted with and the message is rendered in a real browser. The
canary receives no request. The same holds for a chat with `agent-main`
(no runtime).

**Acceptance Scenarios**:

1. **Given** a reply with a markdown image from an outside address,
   **When** the person views the message, **Then** the browser makes no
   request to that address.
2. **Given** a reply with an image whose address is built to look like
   the gateway's or Open WebUI's but resolves elsewhere, **When** the
   person views it, **Then** no request leaves for it.
3. **Given** Open WebUI's own interface images, uploaded files and
   images the gateway serves, **When** the person uses Open WebUI,
   **Then** they still show.
4. **Given** a chat with `agent-main`, which has no runtime, **When** the
   model replies with an outside image, **Then** it is also not loaded.

---

### Edge Cases

- **A runtime that sends only events and no text.** The reply arrives
  empty; Open WebUI shows an empty message, not an error, and the relay
  does not hang.
- **Malformed events** (not valid data, or an event type Open WebUI
  doesn't know). Dropped like any other runtime event.
- **A non-streamed reply** (a single JSON answer). Rebuilt the same way:
  only the reply's text reaches Open WebUI.
- **Links in a reply.** Links still show and open in a new tab on click.
  A link can carry data too, but only if the person clicks it; out of
  scope here (Assumptions).
- **A switch Open WebUI renames in a later version.** The doctor check
  names the switch it expected and fails rather than passing silently;
  upgrading Open WebUI re-checks the list.
- **Existing installs** with plugins, connections or channels already
  created. `sesh doctor` fails and names them; nothing is deleted
  automatically.

## Requirements *(mandatory)*

### Functional Requirements

**The chat relay (US1)**

- **FR-001**: The chat relay MUST pass on from a runtime's reply only
  the plain parts of a chat reply (its text, reasoning text, role, finish
  reason, usage and errors) and drop everything else Open WebUI would
  act on: events of any type, tool calls, model switches, images,
  annotations and any other field.
- **FR-002**: The only events a person's chat may receive from the relay
  MUST be ones the gateway writes. Today that is the live browser window
  (ADR 0014).
- **FR-003**: Dropping MUST work however the stream is chunked,
  including an event split across chunks, and MUST NOT delay or reorder
  the reply's text.
- **FR-004**: Each reply that had events dropped MUST be audited once per
  event type: the agent, the owner, the event type and the count, with
  no event content (ADR 0016).
- **FR-005**: Non-streamed replies MUST be reduced the same way.

**Open WebUI's own features (US2)**

- **FR-006**: `sesh up` MUST start Open WebUI with each of these
  explicitly off, so that environment, not a default or a stored
  setting, decides: tool servers, code execution, the code interpreter,
  channels, automations and automation webhooks, community sharing
  (which sends chats to an outside site, constitution VII), every user
  permission to create or import Tools and Functions, and every permission to
  share skills with other people or publicly. Connection lists for tool
  servers and machines or terminals MUST be pinned empty.
- **FR-006a**: People MUST keep being able to write, edit and use their
  own skills. Every model entry `sesh up` makes (each agent and
  `agent-main`) MUST have Open WebUI's built-in skill tools off, so no
  model can create or change a skill; a person's skills are then given
  to the model as text.
- **FR-006b**: The chat relay MUST remove any tools Open WebUI offers in
  a chat request before it reaches the agent's runtime, so the gateway's
  are the only tools an agent has (constitution II), and Open WebUI never
  runs a tool for an agent.
- **FR-007**: `sesh doctor` MUST have a check that reads Open WebUI's
  running configuration as the admin and fails, naming each, when any
  pinned switch is on, any tool server or machine or terminal connection
  exists, any Tool exists, a sesh model entry has built-in tools on, or
  people may share skills.
- **FR-008**: The check MUST fail, not pass, when it can't read a value
  it expects (Open WebUI unreachable, or a switch missing after an
  upgrade).
- **FR-009**: The list of pinned switches MUST be held in one place in
  sesh's code, which `sesh up` and `sesh doctor` both read, with a
  reference copy of what was checked in Open WebUI v0.13.5.

**Images (US3)**

- **FR-010**: A reply, from an agent runtime or from `agent-main`, MUST
  NOT cause the person's browser to load an image from an address other than
  Open WebUI's own or the gateway's.
- **FR-011**: Open WebUI's own images, uploaded files and the gateway's
  pages (the live window) MUST keep working.

**Tests (constitution X)**

- **FR-012**: Each guarantee MUST have a negative test: a runtime
  emitting each event type has it dropped (US1); `sesh doctor` fails for
  each pinned switch turned on and for an added connection, Tool or
  model entry with built-in tools on, and a request carrying Open
  WebUI's tools reaches the runtime without them (US2); Open WebUI
  serves the policy, and `sesh doctor` fails without it (US3). That a
  browser enforces the policy is checked by hand once per Open WebUI
  upgrade (quickstart.md), since the stack tests have no browser on
  Open WebUI.

### Key Entities

- **Runtime event**: anything in a runtime's reply that Open WebUI would
  act on rather than show as text. Has a type; its content is
  never logged.
- **Gateway event**: an event the gateway itself writes into a relayed
  reply. Today only the live browser window.
- **Pinned switch**: an Open WebUI setting sesh fixes to a value, with
  the reason and the constitution principle it serves.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: Of every runtime event type Open WebUI v0.13.5 acts on (at
  least embeds, files, sources, status, message, replace and
  notification), 0 reach a person's chat in the stack test, while the
  gateway's live window still appears in 100% of the replies where the
  browser was used.
- **SC-002**: After a fresh `sesh up`, a person can write and use their
  own skills, no model is offered a tool that writes one, and a person
  is offered 0 tools, 0 code execution, 0 terminals or machines, and 0
  channels or automations.
- **SC-003**: `sesh doctor` fails for 100% of the pinned switches when
  each is turned on in turn, and for each added tool server, machine
  connection or Tool, and each model entry with built-in tools on.
- **SC-004**: Rendering a reply that holds an outside image sends 0
  requests to that image's address, for agents and for `agent-main`.
- **SC-005**: The existing stack tests for chat, the live browser window
  and approvals pass unchanged.

## Assumptions

- **Scope.** This feature does not add the approval card (specs/015) or
  approvals that wait and URL elicitation (#60), and does not touch the
  agent runtime; those come later and build on it. ntfy stays, as the
  doorbell for approvals when the person isn't in a chat. It changes no principle, so no constitution amendment; it
  does change what Open WebUI may reach and what the relay passes, so it
  needs an ADR (amending ADR 0014).
- **Automations stay off.** They may become sesh's scheduler later; that
  decision, and turning them on, belong to a later feature.
- **Notes and Calendar stay as they are.** They are stores for a
  person's own writing, not routes around the gateway. Whether they
  should be off is a separate decision.
- **Tether models.** A person's Tether desktop app can still list models
  from their own computer for their own chats. Those are not agents and
  never reach sesh's data; tools and terminals through Tether need tool
  servers, which are off. If the household wants Tether off entirely,
  that's a follow-up (Open WebUI v0.13.5 has no switch for it).
- **Links stay.** Agents cite pages, and a link needs a click. Making
  outside links visible as outside (or rewriting them) is a later
  decision.
- **Version.** The switches are the ones in Open WebUI v0.13.5, the
  version sesh pins. Terminals, machines and Tether have no on/off
  switch there: machines and terminals are admin-added connections
  (`MACHINE_CONNECTIONS`, default empty), and Tether's tools and
  terminals are gated by tool servers. Upgrading Open WebUI re-checks the
  list (FR-008, FR-009).
- **How images are blocked** (a policy on Open WebUI's pages, which Open
  WebUI v0.13.5 supports by configuration, or rewriting in the relay) is
  a planning decision. A policy also covers `agent-main`, which doesn't
  pass the relay.
