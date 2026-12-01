# Feature Specification: Personal agents only (multi-user, no Household)

> **Amended by specs/024 (ADR 0031)**: an agent's name here is its id. People and the model see its display name, `sesh` unless the operator sets one.

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-29

**Status**: Draft

**Input**: User description: "Multi-user support: each person chats with their own agents in Open WebUI and nobody else can (the chat relay's owner check, which #25 deferred). Remove the Household as a concept entirely: no Household agents, no shared household data, and `household` is no longer a reserved name. This is the prerequisite for the policy core (specs/015). Operator works from mobile: sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **A person** (a user): has an Open WebUI account and owns agents.
- **The operator:** runs `sesh` on the home server and adds users and agents.
- **Another person** on the same server, who must not reach the first person's agents or data.

Today sesh has two kinds of owner: users, and a built-in shared Household. Only Household agents can run in the chat, because the chat relay can't tell which person is typing. The Household also holds shared memories, documents, feeds and a Google account, with a shared approval topic. Nobody is accountable for a Household agent: anyone can drive it, and anyone on the shared topic approves what it does.

### User Story 1 - Each person chats with their own agents, and nobody else can (Priority: P1) 🎯 MVP

The operator adds ana and links her to her Open WebUI account, then adds an agent for her that runs in the chat:
- `sesh user add ana --email ana@example.org`
- `sesh agent add ana-bot --owner ana --connectors mail,docs,browser --runtime <runtime>`

When ana signs in to Open WebUI, she sees ana-bot in her model list and chats with it. ben signs in and doesn't see it. Even if ben sends a chat request naming ana-bot directly, it is refused, and the refusal is audited. The agent's live browser view goes only to ana.

**Why this priority**: It's the step to each person's own assistant, and the prerequisite for standing rules (specs/015). It closes the cross-user gap #25 recorded.

**Independent Test**: With two people, each with their own agent, each sees and chats with only their own. A request naming the other person's agent is refused, and nothing reaches that agent's runtime.

**Acceptance Scenarios**:

1. **Given** ana linked to her Open WebUI account and ana-bot added with a runtime, **When** ana signs in, **Then** her model list includes ana-bot, and a chat with it works, calling its tools through the gateway with ana's scope.
2. **Given** the same, **When** ben signs in, **Then** his model list doesn't include ana-bot.
3. **Given** ben signed in, **When** he sends a chat request naming ana-bot, **Then** it is refused before it reaches the runtime, and the audit log records the refusal: who tried, which agent, no content.
4. **Given** the Open WebUI admin account, **When** it sends a chat request naming ana-bot, **Then** it is refused the same way. Being the Open WebUI admin is not being ana.
5. **Given** ana's agent uses its browser during her chat, **When** the reply streams, **Then** the live view is added to ana's chat only, and its grant is bound to her.
6. **Given** a request whose signed user header is missing, invalid or expired, **When** it names any agent, **Then** it is refused.

---

### User Story 2 - Every agent and everything it reaches belongs to one person (Priority: P1)

sesh has no Household:
- **Agents:** `sesh agent add` needs `--owner <user>`, and any agent may have a chat runtime.
- **Data:** memories, documents, feeds, Google accounts, site logins and approvals are each one person's. There is no shared pool and no shared approval topic.
- **Names:** `household` is an ordinary user name.

**Why this priority**: Every action has a person behind it, who sees it, approves it and is named in the audit. It also removes a second kind of owner from every connector, page and test.

**Independent Test**:
- `sesh agent add bot --connectors search` without `--owner` is refused, naming the users. With `--owner ana --runtime <runtime>`, it is accepted, and `sesh up` starts its runtime.
- ana's agent recalls, searches and lists only ana's memories, documents and feeds.

**Acceptance Scenarios**:

1. **Given** no `--owner`, or an owner who isn't a user, **When** the operator adds an agent, **Then** it is refused, and the message lists the users and how to add one.
2. **Given** `--owner ana --runtime <runtime>`, **When** the operator adds it, **Then** it is accepted, and `sesh up` starts its runtime.
3. **Given** an agent with a runtime whose owner has no Open WebUI account linked, **When** `sesh up` runs, **Then** the runtime starts, nobody can chat with it until the link exists, and the report says how to link.
4. **Given** an `agents.toml` from before this feature with an agent owned by the Household (or with no owner), **When** the operator runs `sesh up`, **Then** it stops before changing anything, names each such agent, and gives the fix: remove it and add it again with `--owner`.
5. **Given** ana's agent, **When** it remembers a fact, files a document or reads feeds, **Then** only ana's own memories, documents and feeds are involved. The agent is offered no shared or household option.
6. **Given** `sesh user add household`, **Then** it is accepted like any other name.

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
- **A user removed while they own agents:** refused, naming the agents to remove first.
- **The relay can't check a chat:** the gateway can't read the links, or the header can't be verified. The chat is refused, never let through.
- **Open WebUI shows a model anyway** (a cached list): the relay's check still refuses the chat. The model list is a convenience; the relay is the boundary.
- **A stack from before this feature holds Household data** (shared memories, a `sesh-household` account in Paperless and Miniflux, a Household Google grant): sesh no longer reads or writes it. See the assumptions for what happens to it.

## Requirements *(mandatory)*

### Functional Requirements

**Identity**

- **FR-001**: Each user MAY be linked to one Open WebUI account, by email, with `sesh user add <name> --email <email>` or `sesh user link <name> --email <email>`. One email links to at most one user.
- **FR-002**: `sesh up` MUST resolve each linked email to its Open WebUI account id, and give the gateway the mapping from account ids to users, with no passwords or tokens.

**The chat boundary**

- **FR-003**: The chat relay MUST forward a chat request to an agent's runtime only when the request's signed Open WebUI user header verifies and maps to the agent's owner. Otherwise it MUST refuse before forwarding, and audit the refusal (who tried and which agent, no content).
- **FR-004**: The live browser view, and later the approval card (specs/015), MUST be issued only to that owner.

**What each person sees**

- **FR-005**: Each person's Open WebUI model list MUST show their own agents and the shared plain model `agent-main`, and not other people's agents.

**One owner for everything**

- **FR-006**: Every agent MUST have an owner who is a user. `sesh agent add` MUST require `--owner`, and any agent MAY have a runtime.
- **FR-007**: sesh MUST have no Household:
  - no built-in owner;
  - no reserved `household` name;
  - no shared memory, document, feed, Google or site-login scope;
  - no shared approval topic or shared ntfy account;
  - no connector option that writes to a shared pool.
- **FR-008**: `sesh up` MUST stop, naming each agent and the fix, when `agents.toml` holds an agent whose owner isn't a user.
- **FR-009**: Removing a user who still owns agents MUST be refused, naming those agents.

**Checks**

- **FR-010**: `sesh user list` MUST show each user's linked email, and whether its Open WebUI account was found.
- **FR-011**: `sesh doctor` MUST warn when an agent with a runtime has an owner with no linked account, or when a linked email matches no account.
- **FR-012**: No password, token or chat content is printed or logged by any of this.

### Key Entities

- **User:** a name, an approval topic, and an optional link (an email and the resolved Open WebUI account id, or "not found"). Owns agents, memories, documents, feeds, a Google grant and site logins.
- **Agent:** a name, a token hash, connectors, an optional runtime, and exactly one owner, who is a user.
- **Chat check:** the agent, the verified Open WebUI account id, the owner it maps to, and the decision (forward or refuse).

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: In a two-person test, each person chats with their own agent, and every request naming the other's agent is refused before it reaches that runtime.
- **SC-002**: Each person's model list shows exactly their own agents plus `agent-main`.
- **SC-003**: The Open WebUI admin can't chat with any agent.
- **SC-004**: No code path, setting, secret, route or connector option names a Household owner, agent or shared scope. A search of the source finds it only in history (old specs and ADRs), the upgrade refusal, and "household" as the plain word for the home sesh serves.
- **SC-005**: Every existing stack test passes with its Household fixtures moved to a user.
- **SC-006**: `sesh doctor` names every user with a missing or unresolved link, with the fix, in one run.

## Assumptions

- **Open WebUI accounts are made in Open WebUI** by its admin, as today (sign-up is off). sesh links to an account by email, and never creates one or handles its password.
- **The relay already verifies Open WebUI's signed user header** (ADR 0014). This feature adds the owner check.
- **Per-model visibility** uses Open WebUI's own model access grants (research R1). The relay's check is the security boundary either way.
- **`agent-main`** (the plain model, no tools) stays visible to everyone. It has no tools, so it reaches no one's data.
- **Household data from before this feature isn't migrated:**
  - sesh is pre-release, so there are no installs to carry over;
  - a development stack with Household data is reset (its Compose volumes removed, then `sesh up`);
  - nothing in sesh reads or writes that data any more.
- **Sharing between people** (a shared shopping list, a document two people can read) is out of scope. If it comes back, it is an explicit grant from one person to another, not a shared owner.
- **Out of scope:**
  - Telegram;
  - backups;
  - the policy core (specs/015, which follows this);
  - a user control panel.
- **The operator works from mobile:** each step is one command, and the doctor names the fix.
