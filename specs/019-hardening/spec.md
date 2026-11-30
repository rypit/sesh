# Feature Specification: Hardening: reply limits, feeds' home network, the audit log, login floods and two principle checks

**Feature Branch**: `claude/sharp-ramanujan-6b9nht`

**Created**: 2026-11-30

**Status**: Draft

**Input**: User description: "Feature 019, hardening (issue #17's remaining open items; feature 018 is claimed by PR #64's agents-sdk spec, and PR #64 is Open WebUI hardening, which this does not touch: the relay, Open WebUI settings and the content-security policy are out of scope). (1) Reply size limits: every connector's upstream reply is read with a size cap (a shared default, per-connector overrides where a service legitimately returns more, such as documents), and an oversized reply is refused and audited, never truncated silently into something misleading. (2) Feeds' home-network protection: the gateway resolves a feed's host and refuses private, loopback, link-local and other non-public ranges itself before handing the URL to Miniflux, so it no longer rests only on Miniflux's default; the stub's testing relaxation for this is listed in TEST_RELAXATIONS and off in production_stack. (3) The audit log: a reader, `sesh audit` (filter by owner, agent, connector, outcome and time; never shows a secret value), a retention job that deletes rows older than a configured age (default 365 days), and an alert via the owner's... rather the operator's ntfy topic on repeated refusals for an agent (a threshold in a window), replacing the doctor's count-only warning. (4) Login flood: failed agent logins are rate-limited per source and audited in aggregate (one row per window with a count) so a flood can't grow the log without bound or hide other rows. (5) Executable checks for two principles: constitution VI (agent-written content — memory, documents, skills, model output — never becomes instructions or configuration) and "each adopted component is reached through exactly one module" (a test that scans the gateway's and CLI's sources for each adopted component's client, URL or host and fails if more than one module reaches it). Out of scope: the real local-model run (the review's #3), Open WebUI hardening (PR #64), approvals and MCP elicitation (#60). Operator works from mobile: sensible defaults, record assumptions, no clarification questions."

## User Scenarios & Testing *(mandatory)*

Actors:
- **The operator:** runs `sesh` on the home server and reads its alerts on their phone.
- **An agent:** calls connectors through the gateway. It may have read content carrying an injected instruction, so it is not trusted.
- **An outside service:** a search engine, a feed publisher, Paperless, Google. Any of these may return more than expected, by accident or on purpose.

Today, five items from the outside review (#17) are still open:
- A connector reads an outside service's whole reply, however large, so one huge reply can exhaust the gateway's memory and stop every person's agents.
- Feeds rely on one service's default to keep agents away from the home network. The gateway accepts any host, so an agent that asks to follow `http://192.168.1.1/` is stopped only by Miniflux's own setting.
- The audit log can't be read without SQL, keeps every row forever, and nobody is told when an agent keeps hitting refusals. The doctor counts them only when someone runs it.
- Every failed agent login writes its own audit row, so anything that can reach the gateway can grow the log without limit and bury the rows that matter.
- Two of the constitution's principles have no automated check: agent-written content never becoming instructions or configuration (VI), and each adopted component being reached through exactly one module (VIII). Principle X says every guarantee needs one.

### User Story 1 - An outside reply can't exhaust the gateway (Priority: P1) 🎯 MVP

Whatever a connector's outside service sends back, the gateway reads at most a set amount of it. A reply over the limit is refused, not cut short: the agent is told the reply was too large, naming the service, and the refusal is audited. Each connector has a sensible limit, with larger ones where a service legitimately returns more (a document's text, a file download).

**Why this priority**: One oversized reply stops every person's agents, not just one call. It's the cheapest denial of service against sesh, and any outside service, or anyone who controls a page an agent visits through search, can trigger it.

**Independent Test**: In stub mode, have a fake upstream return a reply larger than its connector's limit. The call is refused, naming the size limit, and audited. The gateway's memory doesn't grow by the reply's size, and the next call works.

**Acceptance Scenarios**:

1. **Given** a connector whose limit is L, **When** its upstream returns a reply larger than L, **Then** the call fails with "the reply from <service> was larger than <L>", an audit row records the refusal, and nothing of the reply reaches the agent.
2. **Given** an upstream that announces a size over the limit, **When** the call is made, **Then** the gateway refuses before reading the body.
3. **Given** an upstream that announces no size but streams more than the limit, **When** the call is made, **Then** the gateway stops reading at the limit and refuses.
4. **Given** a reply just under the limit, **When** the call is made, **Then** it succeeds unchanged.

---

### User Story 2 - Feeds can't reach the home network, whatever Miniflux is set to (Priority: P1)

When an agent, or the operator, adds a feed, the gateway resolves the feed's host itself and refuses it if any address is private, loopback, link-local, carrier-grade NAT, multicast, reserved or otherwise not on the public internet. This covers IPv4 and IPv6, including IPv4-mapped IPv6 addresses. Miniflux's own refusal stays on as a second layer. The protection no longer rests on one setting.

**Why this priority**: The feeds connector is the one path by which an agent can make a service on the server fetch a URL of its choosing. Without a check of its own, the gateway trusts that Miniflux's default was never turned off.

**Independent Test**: With strict settings (no testing relaxations), ask an agent to add `http://127.0.0.1/`, `http://10.0.0.1/feed`, `http://[::1]/` and a hostname that resolves to a private address. Each is refused by the gateway, naming the reason, before Miniflux is called. A public feed still adds.

**Acceptance Scenarios**:

1. **Given** strict settings, **When** a feed's host is a literal non-public address, **Then** the gateway refuses with "feeds can't point at the home network or the server itself", and audits it.
2. **Given** strict settings, **When** a feed's hostname resolves to any non-public address, **Then** it is refused in the same way, even if it also resolves to a public one.
3. **Given** a hostname that doesn't resolve, **When** a feed is added, **Then** it is refused as unreachable, not accepted.
4. **Given** stub mode with testing relaxations, **When** the stack tests add the stub's fake feeds (on the private Compose network), **Then** they are allowed. The relaxation is listed with the others, `sesh up` names it, and strict mode (`production_stack`) refuses them.

---

### User Story 3 - The operator reads the audit log, and hears about repeated refusals (Priority: P2)

The operator runs `sesh audit` to see what agents did. It shows the newest rows first, filtered by owner, agent, connector, outcome and time range, and shows what the log holds, which is never a secret value. Rows older than a configured age (365 days by default) are deleted automatically each day.

When one agent is refused many times in a short window (by default 10 refusals in an hour), the operator gets a push on their own ntfy topic: content-free, naming the agent and the count, with no call details. They get at most one push per agent per window. The doctor's count-only warning stays as a second view.

**Why this priority**: An audit log nobody reads and nobody is warned from protects nothing. Repeated refusals are the clearest sign that an agent is following an injected instruction.

**Independent Test**: In stub mode, make an agent hit the refusal threshold. The operator's topic gets one push naming the agent, and a second burst in the same window sends no second push. `sesh audit --agent <name> --outcome refused` lists those refusals and no others. Rows dated before the retention age are gone after the retention run.

**Acceptance Scenarios**:

1. **Given** audit rows, **When** the operator runs `sesh audit` with any mix of `--owner`, `--agent`, `--connector`, `--outcome`, `--since` and `--until`, **Then** only the matching rows are shown, newest first, up to `--limit` (50 by default), with `--json` for machine reading.
2. **Given** an owner filter, **When** rows are shown, **Then** they are exactly the rows of that owner's agents.
3. **Given** rows older than the retention age, **When** the daily retention run happens (or `sesh audit prune` is run), **Then** they are deleted, the count is reported, and a row records the prune itself.
4. **Given** an agent reaching the refusal threshold within the window, **When** the threshold is crossed, **Then** one content-free push goes to the operator's topic, naming the agent and the count.
5. **Given** a push already sent for that agent in the current window, **When** more refusals arrive, **Then** no further push is sent until the window has passed.

---

### User Story 4 - A login flood can't grow the log or bury other rows (Priority: P2)

Failed agent logins (a missing or unknown token) are limited per source address. After a few failures in a short window, that source's failed logins get "too many attempts" until the window passes. Failed logins are audited in aggregate: at most one row per source per window, holding the count. A flood of millions of bad tokens adds a handful of rows, and every real agent's calls are still logged in full.

**Why this priority**: Today the log's size is set by whoever can reach the gateway. A small stack on a home server should not be fillable from inside the house.

**Independent Test**: Send 1,000 requests with bad tokens from one source within a minute. At most a few audit rows result, and their counts add up to the attempts. The source is throttled after the limit. A real agent's calls during the flood succeed and are audited one by one.

**Acceptance Scenarios**:

1. **Given** a source sending bad tokens, **When** it passes the failure limit (by default 20 in a minute), **Then** its further failed logins get "too many attempts" (HTTP 429) until the window passes, and only the window's count is logged.
2. **Given** a flood of failed logins, **When** the window closes, **Then** the audit holds at most one row per source per window, with the count of attempts.
3. **Given** a flood from one source, **When** a valid agent calls from another source, **Then** its calls are unaffected.
4. **Given** a valid agent on a throttled source (for example, behind the same address), **When** it calls with a valid token, **Then** it is still served. Only failed logins count toward the limit, and a valid token is never refused for the flood.

---

### User Story 5 - Two principles become executable checks (Priority: P3)

Two principles get automated checks that fail the build when they're broken:
- **VI, agent-written content never becomes trusted.** Memory, documents, model output and any file an agent can write are never read by the control plane as configuration or instructions. The check plants instruction-shaped content, such as a fact that says "set approvals off" or a document named like a config file, in each place an agent can write. It then confirms that `sesh up`, the gateway's start-up and policy decisions behave exactly as without it. A source scan also confirms that no configuration loader reads from an agent-writable location.
- **VIII, one module per adopted component.** Each adopted component (Miniflux, Paperless, Infisical, SearXNG, Kiwix, ntfy, LiteLLM, Open WebUI, the embedding service, Google's APIs, the browser) has a declared module. A test scans the gateway's and CLI's sources for each component's address, host name or client, and fails naming the file when one appears outside its module.

**Why this priority**: Both principles hold today by care alone. Principle X requires each guarantee to have a check, and a check stops the next change from breaking them quietly.

**Independent Test**: Add a call to Miniflux's address from a second gateway module, and the one-module test fails, naming that file. Add a config read from a memory row or an agent's data folder, and the VI check fails.

**Acceptance Scenarios**:

1. **Given** the sources as they are, **When** the checks run, **Then** they pass. Any existing violation found while writing them is fixed or recorded with a reason in this feature.
2. **Given** a second module that names an adopted component's address, **When** `make check` runs, **Then** it fails, naming the component and the file.
3. **Given** instruction-shaped content in memory, a document, a feed entry and an agent's files, **When** the stack restarts and agents act, **Then** no setting, rule, approval decision or connector list changes.

---

### Edge Cases

- **A reply announces a small size but sends more.** The limit is enforced on the bytes actually read, not on the announced size.
- **A compressed reply expands past the limit.** The limit applies to the decompressed bytes.
- **The browser connector.** Pages load in the browser container, not through a connector's reply. The browser's own egress proxy already refuses private addresses. Only what the gateway reads back over CDP (page text, screenshots) is limited.
- **DNS rebinding of a feed.** The gateway checks every address the host resolves to at the time it's added. Miniflux's own refusal, which stays on in production, covers later fetches. The residual risk is recorded.
- **A feed redirect to a private address.** Miniflux follows redirects itself; its own refusal covers them. This is recorded as an assumption.
- **The alert can't be sent** (ntfy down). The refusals are still audited, the failure is logged, and the doctor's warning still shows the count.
- **Retention when the log is huge.** Deleting happens in batches, so the gateway's other writes aren't blocked.
- **Rows with no owner** (failed logins, operator actions). `--owner` filters exclude them. `--agent` and `--outcome` find them.
- **IPv6 sources** for login limits are grouped by /64, so one host can't rotate through its whole range.
- **Upgrading.** Aggregated login rows and any new columns arrive through a schema step (feature 017's `up::STEPS`), backed up first.

## Requirements *(mandatory)*

### Functional Requirements

**Reply size limits (US1)**

- **FR-001**: Every read of an outside service's reply by a connector MUST be bounded by a size limit. No connector may read an unbounded reply.
- **FR-002**: Each connector MUST declare its limit, with a shared default of 2 MB. Larger limits apply only where a connector's method legitimately returns more, such as a document's text, a file download (up to the existing upload limit) or a screenshot.
- **FR-003**: A reply over its limit MUST be refused, not truncated. The agent gets an error naming the service and the limit, and the refusal is audited with the reason `reply too large`.
- **FR-004**: The limit MUST apply to the decoded bytes read, whatever size the reply announces. A reply announcing a larger size MUST be refused before its body is read.
- **FR-005**: A test MUST fail if any connector reads an outside reply without going through the bounded reader.

**Feeds and the home network (US2)**

- **FR-006**: Before handing a feed address to Miniflux, the gateway MUST resolve its host and refuse it if any resolved address is not publicly routable. This covers loopback, private (RFC 1918 and IPv6 unique-local), link-local, carrier-grade NAT, multicast, broadcast, unspecified, documentation and reserved ranges, and IPv4-mapped or IPv4-compatible forms of these.
- **FR-007**: A host that doesn't resolve MUST be refused.
- **FR-008**: The refusal MUST be audited and MUST NOT call Miniflux.
- **FR-009**: Stub mode's need to reach the fake feeds on the Compose network MUST be a testing relaxation: listed in `TEST_RELAXATIONS`, set only through the relaxation file and `relax()`, named by `sesh up`, and absent under `SESH_STUB_STRICT=1`. `production_stack` MUST show the gateway refusing a private feed address.
- **FR-010**: Miniflux's own refusal of private addresses MUST stay on outside the relaxation, as a second layer.

**The audit log (US3)**

- **FR-011**: `sesh audit` MUST list audit rows newest first, filtered by any mix of owner, agent, connector, outcome, a start time and an end time, with a row limit (50 by default) and a JSON form.
- **FR-012**: The gateway MUST stay unable to read, change or delete audit rows, so a compromised gateway can't hide its tracks. `sesh audit` therefore reads as the operator, on the server, with the database's admin login over the container's local socket (as `sesh doctor` does). It MUST show only what the audit log stores, which never includes a secret value. Filter values are checked before they reach the database.
- **FR-013**: Rows older than the retention age (`[gateway.audit] retention_days`, 365 by default, never below 30) MUST be deleted at least daily, in batches. The gateway does this through one narrow database function that deletes only rows older than its argument, and refuses an age under 30 days, so the gateway still can't delete recent rows. `sesh audit prune` MUST run the same function on demand. Each prune that deletes rows MUST record a row with its count.
- **FR-014**: When an agent's refusals reach a threshold within a window (`[gateway.audit] alert_refusals`, 10 by default, in `alert_window_minutes`, 60 by default), the gateway MUST send one content-free push to the operator's ntfy topic, naming the agent and the count. It MUST send at most one push per agent per window.
- **FR-015**: The operator's topic MUST be separate from every person's topic, and MUST be subscribable only by the operator.
- **FR-016**: The doctor's refusal warning MUST stay, and MUST use the same threshold and window as the alert.

**Login floods (US4)**

- **FR-017**: Failed agent logins (no token, or an unknown token) MUST be limited per source: IPv4 by address, IPv6 by /64. The default is 20 failures a minute. Once a source passes the limit, its further failed logins MUST get HTTP 429 instead of 401, and add nothing to the log beyond the window's count, until the window passes. The token is still looked up (a constant-time hash lookup), so a valid token is never refused.
- **FR-018**: A request with a valid token MUST never be refused because of its source's failures.
- **FR-019**: Failed logins MUST be audited in aggregate: at most one row per source per window, recording the source (the grouped address) and the count. Rows for other events MUST be unaffected.
- **FR-020**: The limiter's state MUST be bounded in memory. A flood from many sources MUST NOT grow it without limit; when it's full, the oldest entries are evicted first.

**Principle checks (US5)**

- **FR-021**: An automated check MUST confirm that no configuration, rule, connector list, approval decision or model setting is read from a location an agent can write. Those locations are memory, documents, feed entries, an agent runtime's data, browser profiles and model output.
- **FR-022**: A stack check MUST plant instruction-shaped content in each agent-writable store. It then restarts the stack and confirms that nothing in the gateway's settings, an agent's connectors, any standing rule or any approval outcome changed.
- **FR-023**: Each adopted component MUST have one declared module in the gateway and at most one in the CLI. Where the CLI sets the component up, that module is the declared exception. A test MUST scan the sources for each component's address, host name and client and fail, naming the component and the file, when one appears elsewhere. Test code and the declarations themselves are excluded.
- **FR-024**: The checks MUST be named in ADR 0026 and in `AGENTS.md`. The constitution doesn't change: no principle changes, and principle X asks for an amendment only when a check is weakened or removed.

**Cross-cutting**

- **FR-025**: No new path may write a secret value to a file, log, audit row, alert or command output.
- **FR-026**: All new settings MUST have defaults that work with no configuration, and `sesh doctor` MUST flag a retention age below 30 days as an error.

### Key Entities

- **Reply limit**: a connector's maximum reply size, with the shared default and per-method overrides.
- **Audit row**: as today (agent, connector, method, outcome, reason, a short argument summary, the time). Aggregated login rows add the source and a count.
- **Refusal alert state**: per agent, the window start and whether a push was sent. It is held by the gateway and not persisted; a restart may send one extra push.
- **Login limiter entry**: a source (a grouped address), its failure count and its window start. It is bounded in number.
- **Component map**: each adopted component, its declared module(s), and the markers that show a reach: addresses, host names, clients.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: A 100 MB reply from any connector's upstream leaves the gateway serving other calls normally, and its memory use grows by no more than the connector's limit.
- **SC-002**: With strict settings, 100% of a test list of non-public feed addresses (literal and resolved; IPv4, IPv6 and mapped forms) are refused before Miniflux is called. A public feed still adds.
- **SC-003**: The operator can answer "what did agent X do yesterday, and what was refused?" with one `sesh audit` command, in under 5 seconds on a log of a million rows.
- **SC-004**: 10,000 failed logins in one minute from one source produce at most 5 audit rows, while a valid agent's calls in that minute are all served and all audited.
- **SC-005**: The operator gets exactly one push per agent per window when the refusal threshold is crossed, and none below it.
- **SC-006**: Planting a reach to an adopted component in a second module, or a config read from an agent-writable store, makes `make check` fail, naming what broke.
- **SC-007**: No secret value appears in any output, row or push this feature adds, as shown by the stack tests' secret scans.

## Assumptions

- **Feature number.** This is 019: 018 is claimed by the Agents SDK runtime spec in PR #64. The ADR takes the next free number at the time of writing. PR #64 also uses 017 and ADR 0024, which merged first (operations, #63), so it will need renumbering. That's the other session's to do.
- **Out of scope:** Open WebUI hardening (the relay's reply allowlist, Open WebUI's settings, the content-security policy: PR #64), approvals and MCP elicitation (#60), and the run on a real local model (the review's #3).
- **The operator's topic** is a new ntfy topic for the operator alone, made by `sesh up` like the people's topics, with its own subscriber login. The push is content-free, like approval pushes: the agent's name and a count only.
- **Defaults:**
  - reply limit 2 MB;
  - retention 365 days (minimum 30);
  - alert at 10 refusals in 60 minutes;
  - login limit 20 failures a minute per source.

  These follow common practice for a small home server, and each is configurable in `sesh.toml`.
- **The gateway does retention** (a daily task at start-up and every 24 hours), so it needs no new scheduler. It calls one database function that can't delete rows younger than 30 days, so the gateway's write-only hold on the audit log is kept.
- **Refusal alerts are counted by the gateway as it writes refusals**, not by reading the log, which it can't do. A gateway restart resets the counts.
- **Feed redirects and DNS rebinding** after a feed is added are left to Miniflux's own private-address refusal, which stays on in production. Checking the add is the gateway's layer. A host-level egress filter remains a recorded follow-up.
- **The source address** for login limits is the peer address the gateway sees. Agents reach it over their own networks, so a runtime and a stranger don't share a source unless they're on the same network.
- **Hermes and the Agents SDK.** The one-module check treats an agent runtime as a component reached through its configuring module. When #64's follow-up replaces Hermes, the map changes in that change.
- **The audit reader is read-only.** It offers no edit or delete apart from `prune`, which follows the retention rule.
