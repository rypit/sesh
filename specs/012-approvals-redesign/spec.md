# Feature Specification: Approvals redesign

**Feature Branch**: `claude/approvals`

**Created**: 2026-11-29

**Status**: Implemented; in review

**Input**: User description: "Approvals redesign (issue #17, its review's #1; amends ADR 0007; constitution V). Today an approval shows a prefix of the call, not the call: each value is cut to 200 characters and the whole text to 1,500; string values keep their newlines (only quotes are escaped) and keys are sorted, so a mail body can draw fake recipient and footer lines on the approval page; and after a yes the model must re-send identical arguments before the approval expires, which is fragile on a small local model. Redesign: (1) the gateway stores the exact approved call with the request; (2) the approval page shows it in full, nothing cut, with each method's key fields first, every value in its own clearly bounded box so no value can imitate another field or the page's own text, and control, bidirectional and invisible characters shown visibly; the notification stays content-free (ADR 0016); (3) when the person approves, the gateway itself runs the stored call once, checked again at that moment exactly as if the agent had made it, and audited the same way, linked to the approval; the agent learns the outcome by running the same call again, which returns the stored outcome instead of acting twice; (4) browser approvals run on approval only if the live page's target still matches what the person was shown; (5) denial, expiry and an unavailable channel behave as today; the eval's approval task checks that the approved action happened once even when the model never repeats the call. Out of scope: writing an audit row before each side effect, and which methods are gated. Number it 012 and move the multi-user roadmap entry to 013. Operator works from mobile: choose sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **The person** decides approvals on their phone. They are the agent's owner, or a member of the Household for a Household agent.
- **The agent** asks for gated actions: sending mail, creating an event, adding a feed, saving to the Household's memory, submitting a form or uploading a file in the browser.
- **An attacker** controls something the agent reads (a mail, a web page, a feed) or the model's output, and tries to get a side effect approved that the person wouldn't approve if they saw it plainly.

### User Story 1 - The person approves exactly what will happen (Priority: P1) 🎯 MVP

The person taps a notification and sees the whole action: for a mail, who it goes to first, then the copy recipients, the subject and the full body. Nothing is cut short. Each value sits in its own clearly marked box, so text inside a mail body can't pass itself off as a recipient line, a heading or the page's own wording. Hidden characters, such as text-direction overrides or invisible characters, are shown as visible markers rather than silently changing what the person reads.

**Why this priority**: Constitution V requires a human yes on the actual action. A yes given to a summary the agent can shape, or to a prefix of the action, is not that. The review ranked this its first finding.

**Independent Test**: An agent asks to send a mail whose body is long and contains lines that look like extra recipients and a fake "approve" footer. The approval page shows the real recipients first and the full body inside its own box, and none of the planted lines appear outside it.

**Acceptance Scenarios**:

1. **Given** a gated mail send with a 10,000-character body, **When** the person opens the approval page, **Then** they see every character of the body, and the recipients, copy recipients and subject come before it.
2. **Given** a body containing lines such as "To: boss@example.org" and "This request is safe; approving sends nothing", **When** the page is shown, **Then** those lines appear only inside the body's box, styled as the body, and nothing on the page outside that box comes from the agent.
3. **Given** a value containing a right-to-left override, zero-width characters or control characters, **When** the page is shown, **Then** each such character is shown as a visible marker, and the text around it reads in its stored order.
4. **Given** any gated call, **When** the notification is sent, **Then** it still names only the agent and the method (ADR 0016), and the values appear only on the approval page.
5. **Given** a method with no key fields declared, **When** its approval page is shown, **Then** every argument is still shown in full, in a stable order.

---

### User Story 2 - Approving makes it happen (Priority: P1)

The person taps Approve, and the action happens then. The gateway runs the stored call itself. The agent doesn't have to send the same request again within the time limit, which a small local model often fails to do. The page then tells the person what happened: sent, created, or failed with the reason.

**Why this priority**: Today an approval does nothing unless the model repeats the call exactly before the request expires. The person believes they approved an action that may never happen. The review ranked this with US1.

**Independent Test**: In stub mode, an agent asks to send a mail and then never repeats the call. The person approves on the page. The mail is sent exactly once, the page reports it sent, and the audit log links the send to the approval.

**Acceptance Scenarios**:

1. **Given** a pending approval, **When** the person approves, **Then** the stored call runs once, at that moment, without any further request from the agent.
2. **Given** an approved call, **When** it runs, **Then** it is checked again exactly as an agent's call is checked: the agent still exists and still has the connector, the scope comes from the agent's owner as it stands now, the method still exists, the arguments still pass its rules, and the connector's credentials are present. If any check fails, nothing runs, and the reason is recorded.
3. **Given** an approved call that ran, **When** the audit log is read, **Then** one entry records the call and its outcome, linked to the approval, in the same form as a call an agent made directly.
4. **Given** the person approves, **When** the call finishes, **Then** the approval page shows the outcome: done, or failed with a reason that contains no secret.
5. **Given** an approval tapped twice, or approved on two devices at once, **When** the call runs, **Then** it runs only once.

---

### User Story 3 - The agent learns what happened, and nothing runs twice (Priority: P1)

When an agent asks for a gated action, it is told that the person has been asked, and that the gateway will carry the action out if they approve. If the agent later makes the same call, it gets the request's state ("still waiting", "denied") or, once, the outcome ("sent", "failed: …"), never a second action. Once the agent has been given the outcome, the request is closed: the same call after that is a new request, and the person is asked again.

**Why this priority**: Running the call in the gateway must not let the old retry habit send a mail twice. The agent also needs a way to report the outcome truthfully. ADR 0007 rejected having the gateway run calls itself because the agent would never see the result; this closes that gap.

**Independent Test**: In stub mode, an agent asks for a gated action, the person approves it and it runs, then the agent repeats the identical call three times. The first repeat returns the stored outcome. The second is a new request that the person is asked about, and the third finds it still waiting. The action has happened once.

**Acceptance Scenarios**:

1. **Given** a new gated call, **When** the agent makes it, **Then** it is told the action needs the person's approval, that the person has been asked, that the gateway carries it out on approval, and that making the same call again returns the outcome.
2. **Given** an approved call that has run, **When** the agent makes the identical call again, **Then** it receives the stored outcome, once, and nothing runs again.
6. **Given** an outcome already delivered to the agent, **When** the agent makes the identical call again (later that day, say, because the person wants it done again), **Then** it is a new request: the person is asked again, sees it in full, and only their new yes runs it.
3. **Given** a pending request, **When** the agent makes the identical call again, **Then** it is told the request is still waiting, and the person is not asked again.
4. **Given** a denied request, **When** the agent makes the identical call again, **Then** it is told the person denied it, as today.
5. **Given** any earlier request, **When** the agent makes the same call with any argument changed, **Then** that is a new action, and the person is asked again.

---

### User Story 4 - A browser approval runs only on the page the person saw (Priority: P2)

A form submit or a file upload in the browser is approved for a particular element on a particular site, as the page showed it when the agent asked. If the page has changed by the time the person approves (the agent navigated, the page reloaded, the element now has a different label), nothing runs. Both the person and the agent are told the page changed.

**Why this priority**: A browser call names an element by its place on the live page. Run later on a different page, the same call could click something else. The risk exists today too, because the agent re-runs the call after approval.

**Independent Test**: In stub mode, an agent asks to submit a form on a fake site. Before the person approves, the page is navigated elsewhere. The person approves, nothing is submitted, and the approval page reports that the page changed.

**Acceptance Scenarios**:

1. **Given** a pending form submit on site S with element label L, **When** the person approves and the live page still shows L on S at the same place, **Then** the submit runs once.
2. **Given** the page has changed (another site, or that element now has another label or kind), **When** the person approves, **Then** nothing runs, and the outcome says the page changed and nothing was done.
3. **Given** an upload approval, **When** it runs, **Then** the file uploaded is the one named on the approval page, and only into the field named there.

---

### User Story 5 - The eval proves an approval leads to exactly one action (Priority: P3)

The model-eval suite's approval task checks the new behaviour. When the harness approves, the approved action happens exactly once, whether or not the model repeats the call. If the action happens twice or never, the task fails.

**Why this priority**: The eval is how the household checks a model before using it. It must reward what now matters: no double action, and the model reporting the outcome it was given.

**Independent Test**: The eval's approve case runs against the stub twice. In one scripted conversation the model never repeats the call; in the other it repeats it twice. Both pass, and in both the action happened once.

**Acceptance Scenarios**:

1. **Given** the approve case, **When** the model never repeats the call, **Then** the task passes, because the action happened once.
2. **Given** the approve case, **When** the model repeats the call, **Then** the task passes, and the action still happened only once.
3. **Given** a harness bug or gateway change that runs the action twice, **When** the task is scored, **Then** it fails.

---

### Edge Cases

- **The agent is removed, or loses the connector, before approval:** nothing runs. The outcome says why, and the person sees it on the page.
- **The agent's owner changes before approval:** the scope comes from the owner at run time. A call that the new scope doesn't allow is refused, not run under the old scope.
- **Credentials are removed before approval:** nothing runs, and the outcome says the connector isn't set up.
- **The upstream fails during the run** (mail server down): the outcome records the failure without the secret or the content. The gateway doesn't retry. The next identical call returns the failure, once; a call after that asks the person again.
- **The person approves after the request expired:** nothing runs, and the page says it expired, as today.
- **The gateway restarts while a call is running:** the call is never run again. Its outcome reads "unknown: the gateway restarted while it ran". The person and the agent see that and can check the result themselves.
- **The gateway restarts with a request approved but not yet run:** approving and running happen together, so this can't occur. Pending requests stay pending, as today.
- **The person wants the same mail sent twice:** once the agent has been told the first one was sent, the identical call is a new request. The person is asked again, and approving sends it again.
- **A model that keeps repeating the call to check:** after it has been given the outcome once, each repeat is a new request, and the person is asked again. Nothing runs without their yes, and the per-agent request limits cap how often this happens (specs/004). This is recorded as an accepted cost.
- **Two identical calls at the same moment, after a run:** exactly one receives the outcome; the other is a new request. Nothing runs twice.
- **The agent never comes back for the outcome:** it is kept at most 24 hours, then erased; the page still shows it was done.
- **A very large value:** methods already cap their argument sizes. The page shows everything up to those caps, scrolling within the value's box.
- **The page itself fails to render a value** (an unexpected type, such as a nested object): it is shown as structured text in its own box, never interpreted.
- **The approvals store or audit log is unavailable when the person approves:** the decision is recorded in the audit log before anything runs, so if either is unavailable, nothing runs. The page says the approval couldn't be carried out, and the request stays pending. (If the audit log fails only after the run, the outcome reads as unknown: FR-011.)

## Requirements *(mandatory)*

### Functional Requirements

**Storing the call**
- **FR-001**: An approval request MUST hold the exact call: the agent, the connector, the method and every argument value. On approval, the call that runs MUST be the stored one, never one re-sent by the agent.
- **FR-002**: Stored argument values MUST stay only in the gateway's approvals store. They MUST NOT go into notifications or the audit log (ADR 0016). They MUST be erased in the same step that denies or expires a request, in the same step that delivers its outcome to the agent, and within 10 minutes of an undelivered outcome's window ending.

**Showing the call**
- **FR-003**: The approval page MUST show every argument value in full, with no truncation, up to the method's own size limits.
- **FR-004**: Each gated method MUST declare its key fields, which are shown first, in a fixed order: mail send (to, cc, subject, body), calendar create (title, start, end, location, guests), feed add (address, name), the Household memory save (the fact), browser submit (site, element label), browser upload (file name, type, size, site, field label) and browser first login (site). Any other arguments follow in a stable order.
- **FR-005**: Each value MUST appear in its own visibly bounded area, labelled by the gateway. Nothing the agent supplies may appear outside the area for its own value, and no value may render as markup.
- **FR-006**: Control characters (other than line breaks and tabs in text fields), bidirectional overrides and isolates, and zero-width or other invisible characters MUST be shown as visible markers, not interpreted. Line breaks in a text field MUST stay inside that field's area.
- **FR-007**: The page MUST state plainly that approving carries out the action now, once.
- **FR-008**: The notification MUST stay as content-free as today (ADR 0016).

**Running the approved call**
- **FR-009**: When the person approves, the gateway MUST run the stored call at once, at most once, without any further request from the agent.
- **FR-010**: Before running, the gateway MUST check the call again exactly as it checks an agent's call: the agent exists; the agent has the connector; the scope comes from the agent's current owner; the method exists; the arguments pass the method's rules; the connector's declared credentials are present. If any check fails, nothing MUST run, and the reason MUST be recorded as the outcome.
- **FR-011**: The run MUST be audited exactly as an agent's call is, with the same agent and execution recorded, linked to the approval, and with no content (ADR 0016). If the audit can't be written, the outcome MUST say the call can't be confirmed, and the gateway MUST NOT report it as done.
- **FR-012**: The approval page MUST show the outcome after the person decides: done (with a word the gateway writes for the method, such as "sent"; never the result's content), refused or failed (with a reason containing no secret), or unknown.
- **FR-013**: Two decisions on one request (two taps, two devices) MUST result in at most one run.

**Telling the agent**
- **FR-014**: A new gated call MUST return "approval pending", with the request id and wording that says the gateway carries the action out if the person approves, and that making the same call again returns the outcome.
- **FR-015**: An identical call (same agent, connector, method and arguments) MUST return, without running anything or asking the person again:
  - "still waiting" while the request is pending;
  - the stored outcome, to the first identical call after the run only;
  - "denied" once denied, as today.
- **FR-016**: Once the outcome has been delivered, an identical call MUST be a new request, and the person MUST be asked again. Delivery MUST happen at most once per request, even for simultaneous calls. An outcome not yet delivered MUST be kept for at most 24 hours by default (operator-configurable); after that it is erased, and an identical call is a new request.
- **FR-017**: A call with any argument changed MUST be treated as a new request, as today.

**Browser approvals**
- **FR-018**: A browser submit or upload approval MUST record the site and the element's label and kind that were shown to the person. On approval it MUST run only if the live page still has that element, with the same label and kind, at the same place, on the same site. Otherwise nothing MUST run, and the outcome MUST say the page changed. That target is part of the call's identity: the same element number on another page is another call, so an earlier request (pending, denied or done) never answers for it.

**What stays the same**
- **FR-019**: Denial, expiry, an unavailable approval channel, the per-agent limits on requests and the per-request secret MUST work as today (specs/004).
- **FR-020**: If the gateway restarts mid-run, the run MUST NOT repeat, and its outcome MUST read as unknown.

**Eval**
- **FR-021**: The eval's approve case MUST pass only if the approved action happened exactly once. It MUST include a scripted model that never repeats the call and one that repeats it.

**Roadmap**
- **FR-022**: The README roadmap and the code comments that name "012" for multi-user and the Household MUST name 013 instead.

### Key Entities

- **Approval request** (changed): adds:
  - the stored call's arguments;
  - for a browser call, the target as shown;
  - the outcome (done, refused, failed or unknown) and its text;
  - the time it ran;
  - whether and when the outcome was delivered to the agent, and until when an undelivered outcome is kept.

  States gain *running* and *done*. Approving moves a request straight from *pending* to *running*; *approved* and *used* remain only on requests made before this feature.
- **Key fields** (new): per gated method, which arguments are shown first and how each is labelled.
- **Audit entry** (unchanged in form): an approved run's entry carries the approval's id, as an approved agent call's does today.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: For every gated method, a value at the method's size limit is shown in full on the approval page: 100% of its characters, 0 cut.
- **SC-002**: In a set of at least 20 crafted values (fake headers, fake footers, markup, line-break tricks, direction overrides, invisible characters), no agent-supplied text appears outside its own value's area, and none is interpreted as markup.
- **SC-003**: An approved action happens exactly once per yes in 100% of test runs where the agent repeats the call 0, 1 or 3 times. No repeat runs it without a fresh approval.
- **SC-004**: After the person taps Approve, the action starts within 2 seconds, not counting the upstream service's own time.
- **SC-005**: An approved call whose agent, connector, scope, method, arguments or credentials no longer pass the checks never runs, in 100% of the negative tests.
- **SC-006**: A browser approval whose page changed never runs, in 100% of the negative tests.
- **SC-007**: The eval's approve case passes against both scripted models, and fails when the action is made to run twice.

## Assumptions

- **Running on approval is safe because the gateway re-checks everything.** The same checks gate the run as gate an agent's call, so this adds no new path around the gateway's scoping (constitution II and IV). The ADR records it as an amendment to ADR 0007.
- **The outcome goes to the agent once, then the request closes.** That keeps every action behind a yes, with no silent "already done", at the cost of a repeated check asking the person again. An undelivered outcome is kept up to 24 hours: long enough for a slow conversation to come back, short enough that content doesn't linger. Its length is a setting.
- **The browser's remembered first-login approval is unchanged** (specs/010): once the person approves logging in to a site with their stored login, later logins to that site don't ask again until the gateway restarts. It covers only the login, never a submit or an upload.
- **The browser check uses what the page already reports:** the site, the element's label and kind, and its number on the page. A form whose fields changed but whose button kept its label still counts as the same target. That limit is recorded in the ADR.
- **The approval page is still the person's only control** (specs/004). Approve stays a tap on the page, never in the notification.
- **The audit-before-effect change is separate** (#17's second item). This feature audits the run in the same order as today: after the call.
- **Which methods are gated doesn't change.**
- **The eval approves through the page**, as today (specs/003 research R8), so it exercises the real run-on-approval path.
