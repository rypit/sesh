# Feature Specification: Agents SDK runtime (the previous runtime removed)

> **Amended by specs/024 (ADR 0031)**: the gateway's identity block comes first in every request the runtime receives, and the runtime's call before a turn fetches the owner's profile with recall.

**Feature Branch**: `claude/inspiring-mccarthy-0cn860`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Agents SDK runtime: replace the previous agent runtime (ADR 0012) with an agent runtime built on the Cloudflare Agents SDK, running under standalone workerd in one container per agent, and remove every trace of the previous runtime in the same change, including past specs and ADRs. Builds on the spike in docs/research/agents-sdk-runtime.md. The runtime meets a runtime contract: it serves /v1/chat/completions (streamed and not) behind the gateway's chat relay, which since specs/018 passes on only a plain reply; it gets its tools only from the gateway's MCP endpoint (no built-in tools; a build-time check refuses any opt-in SDK module); it calls models only through LiteLLM by alias; it has no route out: an egress worker forwards only the gateway's and LiteLLM's host names, on top of the Compose pair networks. Credentials live only in the egress worker, so the agent's isolate never holds them and the SDK never persists them; a negative test checks no credential is in the runtime's data directory. Memory recall before each turn moves into the runtime, presenting facts as untrusted data. Build-time shims replace platform-only imports. The runtime's npm dependencies go through scripts/npm-check.py; postal-mime (MIT-0) and caniuse-lite (CC-BY-4.0) need a licence decision. MCP URL-mode elicitation (#60) is advertised but answers are never trusted; form mode is not offered. Scheduling stays out (#62). Every guarantee keeps a negative test: agent_stack, browser_stack and memory_stack move to the new runtime. Needs a new ADR superseding ADR 0012 and amending ADRs 0002 and 0015, a constitution amendment, SECRETS rows, the network layout, the architecture doc and diagram."

## Context

Each person chats with their own agents in Open WebUI. Behind each
agent with a runtime sits **an adopted open-source agent** (ADR 0012), configured so that
its only tools are the gateway's. The previous runtime ships with dozens of built-in
tools (a terminal, files, a browser, code execution, messaging), which
sesh switches off one by one and then checks stay off. Its memory hook
needs a Python plugin (specs/011). sesh uses little of what the previous runtime offers.

The household has chosen a runtime built on the **Cloudflare Agents
SDK**, run on the open-source Workers runtime on the home server, with
no Cloudflare account. A spike (`docs/research/agents-sdk-runtime.md`)
showed it works there: the agent's state lives on local disk, it calls
the gateway's tools and the model router, and its schedules survive a
restart. It has **no built-in tools**: an agent can do only what sesh's
code gives it. The spike also found that the SDK saves any credential
passed to it in plain text, so credentials have to be kept out of its
reach.

The new runtime replaces the previous runtime in one change, so sesh always has a
working runtime, and the previous runtime then disappears from the repository
entirely.

## User Scenarios & Testing *(mandatory)*

The people involved are the household's users, who chat with their
agents in Open WebUI, and the admin, who runs `sesh agent add`,
`sesh up` and `sesh doctor`.

### User Story 1 - Chatting with an agent works as before (Priority: P1)

A person opens Open WebUI and chats with their own agent. Replies stream
in as they do today. The agent searches, checks the weather, reads mail,
files documents, follows feeds and uses its browser through the gateway,
asks for approval where it must, and remembers what the person told it.
The person can't tell which runtime is underneath, except that it's
lighter on the server.

**Why this priority**: The runtime exists to serve these chats. If they
regress, nothing else in this feature matters.

**Independent Test**: In the stack, with the stub model, a person chats
with their agent through Open WebUI. Each scripted step (search,
weather, mail, documents, feeds, browser, an approval, a recalled
memory) gives the same answer it gives today.

**Acceptance Scenarios**:

1. **Given** an agent with a runtime and its owner linked, **When** the
   owner chats in Open WebUI, **Then** the reply streams back through
   the chat relay, and a non-streamed request gets a whole reply.
2. **Given** a question that needs a resource, **When** the agent
   answers, **Then** it got the answer by calling the gateway's tools,
   and the gateway's audit records the call.
3. **Given** a fact the person asked the agent to remember earlier,
   **When** they ask about it in a new chat, **Then** the agent's reply
   uses it. The fact reached the model marked as untrusted data, never
   as instructions.
4. **Given** a call that needs approval, **When** the agent makes it,
   **Then** the approval card appears in the chat (specs/015) and the
   ntfy doorbell rings, as today.
5. **Given** the agent uses its browser, **When** the reply streams,
   **Then** the live window appears in the chat, as today.
6. **Given** another person, or the Open WebUI admin, names the agent,
   **When** they chat, **Then** they are refused before the runtime, as
   today (specs/016).

---

### User Story 2 - The runtime can do only what sesh gives it (Priority: P1)

Whatever a manipulated agent tries, its runtime can reach the gateway's
tools and the model router, and nothing else: no other tool, no other
service, no internet, and no credential it could leak.

**Why this priority**: Constitution I-III. A runtime is assumed
compromised at any moment; these are the guarantees that make that
safe.

**Independent Test**: In the stack, from inside the runtime, every
service and the internet are probed, and only the gateway's agent port
and the model router answer. The tools the model is offered are listed:
only the gateway's. The runtime's stored data is searched for the
agent's credentials: none.

**Acceptance Scenarios**:

1. **Given** a running runtime, **When** the model is offered tools,
   **Then** they are exactly the gateway's, and a request naming any
   other tool runs nothing.
2. **Given** code running inside the agent's runtime, **When** it tries
   to reach any address other than the gateway and the model router
   (another service, the home network, the internet, by name or by
   address), **Then** the attempt is refused inside the runtime, and the
   network also has no route for it.
3. **Given** a runtime that has served chats and been restarted, **When**
   its stored data is searched, **Then** neither the agent's gateway
   token nor its router key appears anywhere in it.
4. **Given** the agent's own code, **When** it looks for its
   credentials, **Then** it has none: they are added to its requests on
   the way out by a part of the runtime the agent can't call.
5. **Given** a build of the runtime that includes any of the SDK's
   optional tool modules (browser, web fetch, web search, skills,
   harnesses, messaging channels), **When** it is built, **Then** the
   build fails and names the module.
6. **Given** the gateway asks the person for something through MCP
   elicitation, **When** the runtime answers, **Then** only URL mode is
   offered, and the gateway trusts no answer from the runtime as the
   person's decision.

---

### User Story 3 - The admin sets up and checks an agent as before (Priority: P2)

The admin adds an agent with a runtime and runs `sesh up`. The runtime
starts with the agent's credentials and nothing else, and `sesh doctor`
reports it healthy and isolated. Existing agents that ran on the previous runtime move
to the new runtime on the next `sesh up`, with a note saying so.

**Why this priority**: The operator path must stay as simple as it is,
and an upgrade must not strand an existing household.

**Independent Test**: On a stack with an agent created before this
feature, `sesh up` moves it to the new runtime and says so; `sesh doctor`
passes; `sesh secret list` shows the runtime's credentials and rotating
one works.

**Acceptance Scenarios**:

1. **Given** `sesh agent add … --runtime <the new runtime> --owner <user>`,
   **When** the admin runs `sesh up`, **Then** the agent's runtime
   starts, reachable only through the chat relay, and `sesh up` reports
   it up with the gateway's tools only.
2. **Given** an agent recorded with an older runtime, **When** the
   admin runs `sesh up`, **Then** it runs on the new runtime instead, the
   old container and its stored data are removed, and the report says
   what moved and that the old runtime's sessions are not carried over.
3. **Given** a running stack, **When** the admin runs `sesh doctor`,
   **Then** it checks each runtime's offered tools, its network and that
   no credential is stored in it, and passes.
4. **Given** the runtime's credentials, **When** the admin lists or
   rotates them, **Then** each has a row saying who reads it and how a
   new value is applied (ADR 0021), and nothing prints a value.

---

### User Story 4 - The previous runtime is gone (Priority: P3)

Nothing in the repository mentions the previous runtime any more: not the code, the
configuration, the tests, the constitution, the architecture document
and diagram, `AGENTS.md`, the README, nor the past specs and ADRs.

**Why this priority**: The household asked for every trace removed.
It's clean-up, so it follows the working runtime.

**Independent Test**: A case-insensitive search of the repository for
The previous runtime's name finds nothing, and a check in `make check` keeps it that way.

**Acceptance Scenarios**:

1. **Given** the change is merged, **When** anyone searches the
   repository for the name, **Then** there are no matches.
2. **Given** a later change reintroduces it, **When** `make check` runs,
   **Then** it fails, naming the file.
3. **Given** past specs and ADRs that described the previous runtime, **When** they are
   read, **Then** they describe "the agent runtime" in neutral terms,
   and the new ADR records the decision that replaced ADR 0012.

---

### Edge Cases

- **The model router or the gateway is down** when a chat arrives: the
  runtime answers with an error message through the relay, quickly, and
  doesn't hang the chat.
- **A reply interrupted mid-stream** (the person stops it, or the relay
  restarts): the runtime stops working on it and holds nothing open.
- **The gateway restarts** while the runtime is up: the runtime
  reconnects to its tools on the next chat without being restarted.
- **The model asks for a tool that doesn't exist**, or returns a
  malformed tool call: the runtime tells the model so and carries on; it
  never runs anything else.
- **A runaway turn** (a model that keeps calling tools): the runtime
  stops after a fixed number of steps and says so.
- **Two chats with the same agent at once**: both are answered; neither
  sees the other's conversation.
- **Memory unavailable**: the chat goes on without recalled facts, and
  the gap is not shown as an instruction to the model.
- **An upgrade from the previous runtime with chats in progress**: the old runtime is
  replaced; Open WebUI keeps the chat history and sends it each turn, so
  conversations carry on.

## Requirements *(mandatory)*

### Functional Requirements

**The runtime contract** (what any runtime sesh runs must meet)

- **FR-001**: The runtime MUST serve chat completions, streamed and not,
  in the format Open WebUI speaks, only to the gateway's chat relay, and
  only with the agent's own API key.
- **FR-002**: The runtime's tools MUST be exactly the gateway's MCP
  tools, reached with the agent's own token. It MUST have no other tool.
- **FR-003**: The runtime MUST call models only through the model router,
  only by alias, with the agent's own aliases-only key (constitution IX).
- **FR-004**: The runtime MUST have no way out but the gateway's agent
  port and the model router: refused inside the runtime itself, and by
  the network (the existing pair networks, ADR 0011).
- **FR-005**: The agent's gateway token and router key MUST NOT be
  readable by the agent's own code, and MUST NOT be written to the
  runtime's stored data, its logs, or anywhere else on disk.

**The new runtime**

- **FR-006**: The runtime MUST be built so that none of the SDK's
  optional tool modules can be included; a build that includes one MUST
  fail and name it.
- **FR-007**: Before each turn, the runtime MUST recall related facts
  through the gateway's memory connector, with the agent's own token,
  and give them to the model inside a block marked as untrusted data.
  Saving and forgetting stay ordinary gateway calls (ADR 0015).
- **FR-008**: The runtime MUST stop a turn after a fixed number of tool
  steps, and MUST answer an unknown or malformed tool call with an error
  to the model, never by running something else.
- **FR-009**: The runtime MUST advertise MCP URL-mode elicitation and
  MUST NOT offer form mode. The gateway MUST NOT treat any elicitation
  answer from a runtime as a person's decision (constitution V, #60).
- **FR-010**: The runtime MUST NOT schedule work of its own; scheduling
  is a gateway decision (#62).
- **FR-011**: The runtime's dependencies MUST pass the project's
  dependency check (licences and advisories), with their versions
  pinned and at least two weeks old when adopted.
- **FR-020**: The runtime MUST be stateless per chat: it takes the
  conversation from each request and keeps no conversation, prompt or
  reply on disk once the turn ends.
- **FR-012**: The runtime MUST keep running without any hosted service:
  no Cloudflare account, no hosted model gateway, no telemetry
  (constitution VII).

**Operator**

- **FR-013**: `sesh agent add … --runtime` MUST accept the new runtime,
  and `sesh up` MUST start one runtime per agent that has one, with its
  credentials, and report it up with the gateway's tools only.
- **FR-014**: `sesh up` MUST move an agent recorded with an older runtime to the new runtime, remove the old container and its stored
  data, and say so.
- **FR-015**: `sesh doctor` MUST check, for each runtime: the tools its
  model is offered, its network layout, and that no credential is in its
  stored data. Each failure names the agent and a fix.
- **FR-016**: Each credential the runtime uses MUST have a row in
  `SECRETS` (ADR 0021): its readers and how a new value is applied.

**Removal**

- **FR-017**: the previous runtime MUST be removed from the repository: code,
  configuration, the memory plugin, tests, documentation, the
  constitution, the architecture document and diagram, `AGENTS.md`, the
  README, and the past specs and ADRs, which are reworded in neutral
  terms. A check in `make check` MUST fail on any reappearance.
- **FR-018**: A new ADR MUST record the change, superseding ADR 0012 and
  amending ADRs 0002 (languages: JavaScript inside the untrusted
  runtime, no Python) and 0015 (recall in the runtime), and the
  constitution's technology constraints MUST be amended to match.

**Tests (constitution X)**

- **FR-019**: Every existing runtime guarantee MUST keep its negative
  test against the new runtime (`agent_stack`, `browser_stack`,
  `memory_stack`, the network and isolation checks), and the stub
  model's scripted runtime chat MUST keep working. New negative tests:
  a credential found in stored data fails; an optional module in the
  build fails; a reach outside the two allowed hosts is refused inside
  the runtime.

### Key Entities

- **Runtime contract**: what any agent runtime must do and must not
  (FR-001 to FR-005). The tests check the contract, not the runtime's
  internals.
- **Agent runtime**: one per agent with a runtime; stateless per chat
  (FR-020). What it stores on local disk is only the SDK's own records,
  holding no conversation and no credential.
- **Egress part**: the part of the runtime the agent's code can't call,
  which holds the agent's credentials and forwards to exactly the
  gateway and the model router.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: 100% of today's scripted chat steps in the stack (search,
  weather, mail, documents, feeds, browser, approval, memory) give the
  same answers on the new runtime.
- **SC-002**: The model is offered 0 tools besides the gateway's, and 0
  probes from the runtime reach anything but the gateway's agent port
  and the model router.
- **SC-003**: 0 occurrences of the agent's credentials in the runtime's
  stored data after chats and a restart.
- **SC-004**: A search of the repository for the previous runtime's name (any case) finds 0
  matches.
- **SC-005**: Each runtime uses at most a tenth of the disk the previous runtime's
  image did (about 1.4 GB), and no more memory than the previous runtime at rest.
- **SC-006**: An existing install with agents on the previous runtime upgrades with one
  `sesh up`, and `sesh doctor` then passes.

## Assumptions

- **Licences.** `postal-mime` (MIT-0) and `caniuse-lite` (CC-BY-4.0) are
  added to `deny.toml`'s allow-list: both are permissive, the first is
  only used for email (stubbed out), the second only by a build tool. If
  the household prefers, the plan can instead keep them out of the
  dependency tree.
- **No Cloudflare account, no hosted services.** Everything runs on the
  home server under the open-source Workers runtime.
- **The relay is unchanged** beyond what specs/018 did: it passes only a
  plain reply, so the runtime can't add status lines or sources to the
  chat; any such display would be gateway-written, in a later feature.
- **Open WebUI keeps the chat history** it has today, so people keep
  their past chats; only the previous runtime's own session records are dropped.
- **Telegram and other messaging channels** are out of scope (the SDK's
  channel modules are excluded by FR-006).
- **Scheduling** stays out (#62), even though the SDK can schedule.
- **Model quality** on a real model is judged in real use on the
  reference Mac; there is no side-by-side comparison with the previous runtime
  (Clarifications).

## Clarifications

### Session 2026-11-30

- Q: Should a real-model comparison with the previous runtime happen before the previous runtime is
  removed? → A: No. The stub-model stack tests are the acceptance check,
  and the new runtime is judged in real use on the reference Mac. There
  is no runtime eval driver in this feature.
- Q: Should the runtime keep each chat's state between turns? → A: No,
  it is stateless: Open WebUI sends the whole history with each request,
  as with the previous runtime today, and the runtime stores nothing per chat
  (FR-020).
