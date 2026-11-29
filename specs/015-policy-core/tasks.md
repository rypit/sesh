---
description: "Task list for feature 015: policy core"
---

# Tasks: Policy core: connector policies and standing rules

**Input**: `specs/015-policy-core/` (spec, plan, research, data-model, contracts, quickstart)

**Prerequisite**: multi-user support (#25) is merged: personal runtimes, users linked to Open WebUI accounts, and the relay's owner check. Household agents are deferred.

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [ ] T001 Amend constitution principle V in `.specify/memory/constitution.md` (version 1.5.0, with a sync report), per research R8. Write ADR `docs/decisions/0023-standing-rules.md`, covering:
  - rules, and who makes them;
  - precedence;
  - uploads never standing;
  - agents personal (after #25), with the Household deferred;
  - the chat card.
- [ ] T002 Migration in `deploy/postgres/gateway.sql`: `policy_rules` and `approval_cards` per data-model.md (`Rule.*`, `Card grant.*`), the `(owner, action)` index on active rules, the version sequence, and grants (INSERT, SELECT and UPDATE for `sesh_gateway`). Then the CLI's migration grants test in `crates/sesh-cli/src/up/mod.rs`.

## Phase 2: Foundational

- [ ] T003 Unit tests first, then `crates/sesh-gateway/src/policy.rs`, per research R3 and contracts/policy.md:
  - `Policy`, `ScopeField` (`Address`, `Host`, `Exact`) and `Scope`;
  - matching;
  - widening checks;
  - precedence;
  - `Decision`.

  Tests:
  - addresses, `@domain`, hosts and `*.host`;
  - look-alikes never match;
  - every address must match;
  - deny beats allow, and with several matching allows the most specific is named;
  - a rule for one recipient never allows another (SC-007: an injected address is never let through);
  - a non-`standing` row never allows;
  - another owner's rule never matches.
- [ ] T004 Unit tests first, then `Connector::policies()`, `action_of()` and `scope_of()` in `crates/sesh-gateway/src/connectors/mod.rs`, with each connector's rows per research R2 (google.rs, feeds.rs, docs.rs, memory.rs, search.rs, geo.rs, browser/mod.rs, and the test connectors). Registry tests:
  - every `Effect::Change` method is in exactly one row;
  - a row's default agrees with `requires_approval` and `may_ask`;
  - `browser.upload` is not `standing`.

## Phase 3: US2, connectors declare their policy, one decision point (P1)

- [ ] T005 [US2] Unit tests first, then the rule store in `crates/sesh-gateway/src/policy.rs`:
  - Postgres and memory variants;
  - the lookup by owner and action, skipping revoked and expired rules;
  - `last_matched_at`;
  - an unavailable store falling back to ask.

  This covers data-model.md `Rule.*`.
- [ ] T006 [US2] Unit tests first, then `policy::decide()` called from `crates/sesh-gateway/src/calls.rs` `gate()`, per research R1:
  - allow by a rule runs the call, with the audit reason "allowed by rule";
  - deny refuses;
  - ask is as today, with `offer`.

  Tests:
  - with no rules, every existing `calls.rs` and approvals test passes unchanged (FR-003);
  - allow and deny by a rule;
  - another owner's rule never applies;
  - the store being down gives ask.

## Phase 4: US1, Always allow from the approval page (P1) 🎯 MVP

- [ ] T007 [US1] Unit tests first, then the approval page in `crates/sesh-gateway/src/pages/approve.rs` and `approvals/render.rs`, per contracts/approvals.md:
  - the four choices;
  - the narrowest scope, preselected;
  - widenings;
  - agents and expiry choices;
  - the POST validated, then the rule saved, then the request decided (012's compare-and-set);
  - no standing choices for non-`standing` rows.

  Tests:
  - widening only declared fields;
  - a scope that doesn't cover the call is refused;
  - a failed rule save decides nothing;
  - the rule's creation is audited before the request's decision (FR-018);
  - Always allow sent for a row that doesn't offer it (upload) is refused;
  - Approve once on a request a rule now covers runs it once, and nothing is approved twice.
- [ ] T008 [US1] Stack step, written first, in `crates/sesh-cli/tests/stack/gateway.rs`. It uses testgate's `note` scope:
  - Always allow from the page;
  - the next call with the same note runs with no new notification;
  - a different note asks.

  Plus a stack step in `secrets_google.rs` `google_docs_stack`: a rule for one recipient; a mail with another address in Cc asks (SC-003).

## Phase 5: US3, manage rules from the command line (P2)

- [ ] T009 [P] [US3] Unit tests first, then `crates/sesh-gateway/src/pages/policy.rs`: the `/admin/policy` routes per contracts/admin-api.md, with their validation and audit.
- [ ] T010 [US3] Unit tests first, then `crates/sesh-cli/src/policy.rs` and the `sesh policy list|allow|deny|revoke` subcommand in `main.rs`, through the admin API.
- [ ] T011 [US3] Stack step, written first, in `gateway.rs`:
  - `sesh policy list` shows the page's rule;
  - `revoke` it, and the next call asks (SC-006);
  - `sesh policy allow` naming another owner's agent is refused.

  Plus `browser_stack`: an upload asks even with a site rule for `browser.submit` (SC-004). Plus `isolation_stack`: an agent token on `/admin/policy` is refused (SC-005).

## Phase 6: US4, the approval card in Open WebUI (P2)

- [ ] T012 [US4] Unit tests first, then the `asked` broadcast in `crates/sesh-gateway/src/approvals/mod.rs`, and card grants (issue, verify, expire) per data-model.md `Card grant.*`.
- [ ] T013 [US4] Unit tests first, then `crates/sesh-gateway/src/relay.rs`: one card embed per request asked during a reply, only when the verified Open WebUI user is the request's owner (research R6). Then the card page, `GET`/`POST /card/{grant}` and `/state`, in `pages/approve.rs`, per contracts/approvals.md.
- [ ] T014 [US4] Stack step, written first, in `crates/sesh-cli/tests/stack/agent.rs`:
  - a gated call during a chat carries one card;
  - approving it on the card runs the call;
  - the card's state shows the outcome;
  - the request's ntfy page shows it as decided (SC-008);
  - the card without its secret shows nothing.

## Phase 7: Polish

- [ ] T015 [P] Docs:
  - `docs/architecture/solutions-architecture.md` (approvals: policies, rules, the card);
  - `AGENTS.md` (every connector declares `policies()`; `sesh policy`);
  - `README.md` (015 on the roadmap).
- [ ] T016 Run `make check`, then locally, one at a time: `gateway_stack` and `agent_stack`. The rest run in CI.

## Dependencies

- **Setup:** T001 and T002 first.
- **Foundation:** T003, then T004.
- **US2:** T005, then T006.
- **US1:** T007 needs T006. T008 needs T007.
- **US3:** T009 needs T005. T010 needs T009. T011 needs T010.
- **US4:** T012, then T013 (which needs T007's page code), then T014.
- **Polish** comes last.

## Implementation strategy

- **The MVP is US2 plus US1:** policies, the decision point, and Always allow from the page.
- **US3 and US4 follow.**
- **One PR.** The stack tests run in CI, with two run locally first.
