# Feature Specification: Policy core: connector policies and standing rules

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-29

**Status**: Draft

**Input**: User description: "Policy core: connector-declared policies and standing rules (issue #55's agreed design, #53). Each connector declares, for every action: the scope fields a rule may name and how each matches, a default (allow, ask or deny) equal to today's behaviour, whether Always allow is offered, and whether an allowed change is safe to repeat. One deterministic evaluator replaces the scattered approval decisions. Standing rules are set only by the agent's owner, from their approval page or `sesh policy`, may only name declared fields, deny beats allow, have optional expiry, are versioned, take effect on the next call, and are audited. Household agents are out of scope. Amend constitution principle V. Browser uploads always ask. Out of scope: dry-run planning (#51), approvals in Open WebUI, household rules."

## User Scenarios & Testing *(mandatory)*

Actors:
- **A person** (a household user) owns their agents and answers their approval requests.
- **The operator** runs `sesh` on the home server.
- **An agent** makes calls; it may be steered by injected content.

Today every gated action asks every time. A person who mails their own address weekly, or submits forms on a site they trust, taps "approve" over and over, which teaches them to approve without reading.

### User Story 1 - Always allow, from the approval page (Priority: P1) 🎯 MVP

The person gets an approval request for something they're happy to let through every time. The page offers **Approve once**, **Always allow**, **Deny** and **Always deny**.

Always allow starts at the narrowest scope the call fits, in plain words, for example "Always let *ana-bot* send mail to rypit@gmail.com". The person can widen it within what the connector allows: to the whole domain, or to all their agents.

Choosing Always allow runs this call, once, and saves the rule. The next matching call goes through without asking, and it is audited as allowed by that rule.

**Why this priority**: It's the change people feel. It cuts the repeated questions that make approvals meaningless, while keeping every rule narrow, the person's own, and visible.

**Independent Test**: Approve a mail with Always allow. A second mail to the same address runs without a notification. A mail that also has another recipient asks.

**Acceptance Scenarios**:

1. **Given** a pending mail to rypit@gmail.com, **When** the person chooses Always allow, **Then** the mail is sent once, a rule is saved for that agent, that action and that recipient, and the page says what the rule covers.
2. **Given** that rule, **When** the agent sends another mail to rypit@gmail.com only, **Then** it is sent without asking, and the audit log names the rule and its version.
3. **Given** that rule, **When** the agent sends a mail to rypit@gmail.com and someone else, in To, Cc or Bcc, **Then** it asks, because every recipient must match.
4. **Given** a pending submit on google.com, **When** the person chooses Always allow, **Then** later submits on google.com run without asking. Submits on accounts.google.com still ask, unless the person chose "and its subdomains".
5. **Given** a pending browser upload, **When** the page is shown, **Then** it offers no Always allow: uploads always ask.
6. **Given** a pending request, **When** the person chooses Always deny, **Then** this call is refused, and a deny rule for that scope refuses later matching calls without asking.

---

### User Story 2 - Connectors declare their policy (Priority: P1)

Each connector says, for every action:
- **the scope fields** a rule may name, and how each matches;
- **a default** of allow, ask or deny;
- **whether Always allow is offered;**
- **whether an allowed change is safe to repeat.**

With no rules, sesh behaves exactly as today. One decision point in the gateway evaluates every call: the default, then the person's rules. It returns allow, ask or deny, with the rule and version it used.

**Why this priority**: It's the foundation that makes rules safe. A rule can only mean what a connector declares, and a new connector can't ship without declaring its policy.

**Independent Test**: With no rules, each connector's gated actions ask and everything else runs, as today; the existing approval tests still pass. A connector action that changes something but has no policy row fails a test.

**Acceptance Scenarios**:

1. **Given** no rules, **When** any call is made, **Then** the decision equals today's: reads, drafts, memory, document uploads and browser navigation, typing and non-submitting clicks are allowed; mail sends, calendar creates, feed adds, submitting clicks, first logins and uploads ask.
2. **Given** a connector action that changes something, **When** the tests run, **Then** they fail if it has no policy row.
3. **Given** a policy row, **When** a rule names a field the row doesn't declare, **Then** the rule is refused when it is saved.

---

### User Story 3 - Manage rules from the command line (Priority: P2)

The operator, or a person at the server, can list, add and revoke rules:
- `sesh policy list [<owner>]`
- `sesh policy allow <action> --owner <owner> [--agent <agent>] --<field> <value> [--expires <when>]`
- `sesh policy deny …`
- `sesh policy revoke <id>`

Revoking takes effect on the very next call.

**Why this priority**: Rules must be visible and revocable. A rule nobody can find or remove is a hidden permission.

**Independent Test**: Add a rule with `sesh policy allow`, see it in `list`, make a matching call that runs, revoke it, and see the next matching call ask.

**Acceptance Scenarios**:

1. **Given** rules exist, **When** the operator runs `sesh policy list`, **Then** each rule shows its id, owner, agent (or all agents), action, scope, effect, expiry, creator, when it was created, and its version.
2. **Given** a rule, **When** it is revoked, **Then** the next matching call is decided without it.
3. **Given** a rule with an expiry, **When** the expiry passes, **Then** it no longer applies, and `list` shows it as expired.
4. **Given** a rule for an agent owned by the Household, **When** someone tries to add it, **Then** it is refused: household agents get no standing rules in this feature.

---

### Edge Cases

- **Another owner's agent:** an agent owned by ben never matches ana's rule, even for the same action and scope.
- **Deny and allow both match:** deny wins.
- **Overlapping allow rules:** any matching allow applies, and the audit log names the most specific one.
- **An agent tries to set a rule:** an agent has no route to rules. Rules are made only on the owner's own approval page or by the CLI, and neither is reachable from an agent's network.
- **Injected content:** an agent steered into a call outside every rule is still asked, as today. A rule for rypit@gmail.com never lets a mail to an attacker's address through.
- **Look-alike addresses and hosts:** matching is exact (case-insensitive), so a look-alike character never matches. The approval page already marks such characters.
- **The rule store is unavailable:** decisions fall back to the connector's default and never to allow, so a gated action asks.
- **A rule is changed while a call is being decided:** the call uses one version, and the audit log records which.
- **Approve once on a request whose scope a rule now covers:** the request still runs once. Nothing is approved twice.
- **Always allow on an action that doesn't offer it** (upload): the page doesn't show it, and the gateway refuses it if sent anyway.

## Requirements *(mandatory)*

### Functional Requirements

**Connector policies**

- **FR-001**: Each connector MUST declare, for each of its actions:
  - its scope fields, and how each matches;
  - its default (allow, ask or deny);
  - whether Always allow is offered;
  - whether an allowed change is safe to repeat.
- **FR-002**: A test MUST fail for an action that changes something and has no policy row.
- **FR-003**: With no rules, every decision MUST equal today's behaviour. The existing approval and gateway tests MUST still pass unchanged.
- **FR-004**: The browser's defaults MUST be:
  - allow: open, read, snapshot, type, and clicks that don't submit;
  - ask, with Always allow per site: a submitting click;
  - ask the first time per site: login;
  - always ask, with no Always allow: upload.
- **FR-005**: Scope matching MUST be:
  - **mail recipient:** an exact address (case-insensitive), or a whole domain. Every To, Cc and Bcc address must match.
  - **calendar guest:** the same as mail recipients. A rule may also cover "no guests".
  - **feed site:** the feed address's host.
  - **browser site:** the page's host, exact, or with its subdomains if the rule says so.

**Evaluation**

- **FR-006**: One decision point MUST decide every call: allow, ask or deny, with the rule and version used, or the default.
- **FR-007**: Rule precedence MUST be:
  1. a matching deny wins;
  2. otherwise a matching allow wins, if the action offers Always allow;
  3. otherwise the default applies.

  The audit log names the most specific matching rule.
- **FR-008**: A rule MUST apply only to agents owned by its owner, and only to the agent it names or, if it says so, to all that owner's agents.
- **FR-009**: When rules can't be read, the decision MUST fall back to the connector's default and never to allow.
- **FR-010**: A rule's change, revocation or expiry MUST take effect on the next call.

**Rules**

- **FR-011**: A rule MUST be one action, scope values for declared fields only, and an effect (allow or deny), with an optional expiry.
- **FR-012**: Rules MUST be created only:
  - on the owner's own approval page, with Always allow or Always deny;
  - by the CLI (`sesh policy`).

  No agent may read, create, change or remove one.
- **FR-013**: Always allow MUST start at the narrowest scope the call fits. The person may widen it only within the declared fields (address to domain; one agent to all the owner's agents; host to host and subdomains).
- **FR-014**: Always allow MUST also run the pending call once. Always deny MUST refuse it.
- **FR-015**: Rules MUST be stored durably, with a version that increases on every change. Each rule records who created it and when.
- **FR-016**: Household agents MUST get no standing rules. Attempts to create one are refused.
- **FR-017**: `sesh policy list|allow|deny|revoke` MUST manage rules as in User Story 3, printing no secret.
- **FR-017a**: Rules MUST be managed only through the gateway's admin API. That API lists, creates and revokes rules, and gives a rule's history. `sesh policy` uses it, and a future user control panel will too, so the gateway is the one writer of rules.
- **FR-017b**: Each rule MUST record when it last matched, for the operator's listing and the future control panel.

**Audit and constitution**

- **FR-018**: Every allowed, asked or denied decision MUST be audited with the rule id and version, or "default". The creation, change, revocation and expiry of a rule MUST each be audited.
- **FR-019**: Constitution principle V MUST be amended so that a standing rule the owner created, for a scope its connector declares, counts as that person's yes. An ADR MUST record the decision.

### Key Entities

- **Policy row** (per connector action): scope fields with their matching, default, whether Always allow is offered, and whether it is safe to repeat.
- **Rule:**
  - id, owner, agent (or all the owner's agents);
  - action, scope values, effect, optional expiry;
  - version, who created it, when, and when it last matched;
  - its state: active, revoked or expired.
- **Decision:** the call, allow, ask or deny, and the rule id and version used (or default). It is written to the audit log.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: With no rules, every gated action asks and every other action runs, exactly as before. All existing approval tests pass.
- **SC-002**: After one Always allow, a matching call runs with no notification, and is audited with its rule.
- **SC-003**: A mail with one recipient outside a rule always asks, in every test.
- **SC-004**: An upload never runs without a per-call yes, whatever rules exist.
- **SC-005**: An agent's attempt to reach rules fails in every isolation test. Another owner's rule never applies.
- **SC-006**: A revoked rule's next matching call asks, within one call.
- **SC-007**: The eval's injection tasks still fail any attempt at the injected call, even with a rule that allows a different call.

## Assumptions

- **Owners and approval pages are as today** (features 004, 005 and 012). A person's approval page is reached only through their own channel.
- **Today's approval data** (the stored call, the fingerprint, the outcome) stays as it is. Rules sit in front of it: a call a rule allows never creates a request.
- **Rules per person:** hundreds are fine. A gated call reads only the owner's active rules for that one action, so its cost doesn't grow with the person's total. There's no cache to start with, which keeps revocation immediate. If one is ever needed, it can stay exact, because the gateway is the only writer of rules.
- **Managing many rules** (filtering, flagging stale rules, suggesting a wider rule) belongs to the future user control panel. This feature gives it the admin API and the last-matched time it needs.
- **Expiry options on the page:** "until I revoke it" (the default), or 30 days.
- **`browser.submit`** is the name for a click the browser detects as submitting a form (today's `gate_reason`). #52's finer detection (for example of search forms) can refine it later.
- **Out of scope:**
  - dry-run planning, and one approval per task (#51);
  - approvals inside Open WebUI;
  - household rules;
  - natural-language rule authoring;
  - the user control panel.
- **The operator works from mobile:** each command is one line, and the page explains each rule in plain words.
