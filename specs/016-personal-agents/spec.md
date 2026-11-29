# Feature Specification: Personal agents in the chat (multi-user)

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-29

**Status**: Draft

**Input**: User description: "Multi-user support: agents are personal for now; a Household agent can come later. Each person chats with their own agents in Open WebUI and nobody else can (the chat relay's owner check, which #25 deferred). This is the prerequisite for the policy core (specs/015). Operator works from mobile: sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **A person** (a household user): has an Open WebUI account and owns agents.
- **The operator:** runs `sesh` on the home server and adds users and agents.
- **Another person** in the same household, who must not reach the first person's agents.

Today only Household agents can run in the chat. sesh refuses a chat runtime for a personal agent, because the chat relay can't tell which person is typing: anyone signed in to Open WebUI could pick ana's agent and use her mail, documents and browser logins.

### User Story 1 - Each person chats with their own agents, and nobody else can (Priority: P1) 🎯 MVP

The operator adds ana and links her to her Open WebUI account, then adds an agent for her that runs in the chat:
- `sesh user add ana --email ana@example.org`
- `sesh agent add ana-bot --owner ana --connectors mail,docs,browser --runtime hermes`

When ana signs in to Open WebUI, she sees ana-bot in her model list and chats with it. ben signs in and doesn't see it. Even if ben sends a chat request naming ana-bot directly, it is refused, and the refusal is audited. The agent's live browser view goes only to ana.

**Why this priority**: It's the step from one shared household assistant to each person's own, and the prerequisite for standing rules (specs/015). It closes the cross-user gap #25 recorded.

**Independent Test**: With two people, each with their own agent, each sees and chats with only their own. A request naming the other person's agent is refused, and nothing reaches that agent's runtime.

**Acceptance Scenarios**:

1. **Given** ana linked to her Open WebUI account and ana-bot added with a runtime, **When** ana signs in, **Then** her model list includes ana-bot, and a chat with it works, calling its tools through the gateway with ana's scope.
2. **Given** the same, **When** ben signs in, **Then** his model list doesn't include ana-bot.
3. **Given** ben signed in, **When** he sends a chat request naming ana-bot, **Then** it is refused before it reaches the runtime, and the audit log records the refusal: who tried, which agent, no content.
4. **Given** the Open WebUI admin account, **When** it sends a chat request naming ana-bot, **Then** it is refused the same way. Being the Open WebUI admin is not being ana.
5. **Given** ana's agent uses its browser during her chat, **When** the reply streams, **Then** the live view is added to ana's chat only, and its grant is bound to her.
6. **Given** a request whose signed user header is missing, invalid or expired, **When** it names a personal agent, **Then** it is refused.

---

### User Story 2 - New agents are personal (Priority: P1)

`sesh agent add` needs an owner: `--owner <user>`. A personal agent may have a chat runtime. Household agents are deferred:
- the existing ones keep working as they do now;
- no new behaviour is built for them;
- the guard that refused personal runtimes is removed.

**Why this priority**: Agents are personal for now, so making the owner explicit avoids an agent ending up shared by accident.

**Independent Test**: `sesh agent add bot --connectors search` without `--owner` is refused, naming the users. With `--owner ana --runtime hermes`, it is accepted, and `sesh up` starts its runtime.

**Acceptance Scenarios**:

1. **Given** no `--owner`, **When** the operator adds an agent, **Then** it is refused, and the message lists the users and how to add one.
2. **Given** `--owner ana --runtime hermes`, **When** the operator adds it, **Then** it is accepted, and `sesh up` starts its runtime, where it was refused before.
3. **Given** an agent with a runtime whose owner has no Open WebUI account linked, **When** `sesh up` runs, **Then** the runtime starts, nobody can chat with it until the link exists, and the report says how to link.
4. **Given** existing Household agents, **When** the operator upgrades and runs `sesh up`, **Then** they keep working exactly as before.

---

### User Story 3 - Links are visible and checked (Priority: P2)

The operator links a person to their Open WebUI account by email, and can see each user's link. `sesh doctor` warns when:
- an agent with a runtime has an owner with no link;
- a linked email matches no Open WebUI account.

**Why this priority**: It turns a silent "why can't ana see her agent?" into a one-line fix.

**Independent Test**: Link ana to an email that has no Open WebUI account. `sesh doctor` warns, naming ana and the fix. After the account exists, the next `sesh up` resolves the link and the doctor passes.

**Acceptance Scenarios**:

1. **Given** `sesh user link ana --email ana@example.org`, **When** `sesh user list` runs, **Then** it shows ana's email, and whether her Open WebUI account was found.
2. **Given** a linked email with no Open WebUI account, **When** the doctor runs, **Then** it warns, naming the user and the fix: create the account in Open WebUI, then `sesh up`.
3. **Given** two users linked to the same email, **When** the second link is made, **Then** it is refused.

---

### Edge Cases

- **A person's Open WebUI account is deleted or recreated:** the next `sesh up` resolves the email again. A chat from the old account id is refused.
- **Two Open WebUI accounts with one email:** Open WebUI doesn't allow that. If it ever appears, `sesh up` leaves the user unresolved and reports the link as ambiguous.
- **A person renamed in Open WebUI:** the link is by account id, so names don't matter.
- **An agent changes owner:** remove it and add it again, as today. Access follows the new owner on the next `sesh up`.
- **A user removed while they own agents:** refused, naming the agents to remove first. Today removal goes ahead and leaves the agents without an owner.
- **The relay can't check a chat:** the gateway can't read the links, or the header can't be verified. The chat is refused, never let through.
- **Open WebUI shows a model anyway** (a cached list, or an admin view): the relay's check still refuses the chat. The model list is a convenience; the relay is the boundary.

## Requirements *(mandatory)*

### Functional Requirements

**Identity**

- **FR-001**: Each household user MAY be linked to one Open WebUI account, by email, with `sesh user add <name> --email <email>` or `sesh user link <name> --email <email>`. One email links to at most one user.
- **FR-002**: `sesh up` MUST resolve each linked email to its Open WebUI account id, and give the gateway the mapping from account ids to users, with no passwords or tokens.

**The chat boundary**

- **FR-003**: The chat relay MUST forward a chat request to a personal agent's runtime only when the request's signed Open WebUI user header verifies and maps to the agent's owner. Otherwise it MUST refuse before forwarding, and audit the refusal (who tried and which agent, no content).
- **FR-004**: The live browser view, and later the approval card (specs/015), MUST be issued only to that owner.
- **FR-005**: Household agents keep today's behaviour unchanged. (Deferred: who acts for the household.)

**What each person sees**

- **FR-006**: Each person's Open WebUI model list MUST show their own agents and the shared plain model `agent-main`, and not other people's agents.

**Agents**

- **FR-007**: `sesh agent add` MUST require `--owner`. A personal agent MAY have a runtime: the guard against personal runtimes is removed, in `sesh agent add` and in `sesh up`.
- **FR-008**: Removing a user who still owns agents MUST be refused, naming those agents.

**Checks**

- **FR-009**: `sesh user list` MUST show each user's linked email, and whether its Open WebUI account was found.
- **FR-010**: `sesh doctor` MUST warn when an agent with a runtime has an owner with no linked account, or when a linked email matches no account.
- **FR-011**: No password, token or chat content is printed or logged by any of this.

### Key Entities

- **User link:** a household user, an email, and the resolved Open WebUI account id (or "not found").
- **Chat check:** the agent, the verified Open WebUI account id, the owner it maps to, and the decision (forward or refuse).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a two-person test, each person chats with their own agent, and every request naming the other's agent is refused before it reaches that runtime.
- **SC-002**: Each person's model list shows exactly their own agents plus `agent-main`.
- **SC-003**: The Open WebUI admin can't chat with any personal agent.
- **SC-004**: Existing Household agents and every existing stack test keep working after the upgrade, with only `--owner` added where tests create agents.
- **SC-005**: `sesh doctor` names every user with a missing or unresolved link, with the fix, in one run.

## Assumptions

- **Open WebUI accounts are made in Open WebUI** by its admin, as today (sign-up is off). sesh links to an account by email, and never creates one or handles its password.
- **The relay already verifies Open WebUI's signed user header** (ADR 0014). This feature adds the owner check.
- **Per-model visibility** uses Open WebUI's own model access settings. Which settings, in Open WebUI v0.13.5, is a research item for the plan. The relay's check is the security boundary either way.
- **`agent-main`** (the plain model, no tools) stays visible to everyone.
- **Household agents are deferred:**
  - existing ones keep today's behaviour;
  - `--owner household` is still accepted explicitly, for existing tooling such as the eval's own agent;
  - no new Household features are built.
- **Out of scope:**
  - the Household agent's design;
  - Telegram;
  - backups;
  - the policy core (specs/015, which follows this);
  - a user control panel.
- **The operator works from mobile:** each step is one command, and the doctor names the fix.
