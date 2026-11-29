---
description: "Task list for feature 016: personal agents in the chat"
---

# Tasks: Personal agents in the chat (multi-user)

**Input**: `specs/016-personal-agents/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [ ] T001 Write ADR `docs/decisions/0022-personal-agents-in-the-chat.md` (research R8), covering:
  - the relay's owner check;
  - links by email, resolved to account ids;
  - Open WebUI's grants as a convenience, not the boundary;
  - Household agents deferred;
  - options considered.

## Phase 2: Foundational

- [ ] T002 Unit tests first, then in `crates/sesh-core/src/lib.rs` (data-model.md, User):
  - `User.email` and `User.webui_id`, both optional and skipped when absent;
  - validation: email shape, unique email, unique id, an id needs an email;
  - `UsersFile::by_webui_id`.

  Tests: older files load; each invalid case is refused.

## Phase 3: User Story 1 - each person chats with their own agents (P1) 🎯 MVP

- [ ] T003 [US1] Unit tests first, then `relay::chat_access` in `crates/sesh-gateway/src/relay.rs`, for every row of data-model.md's Chat access table:
  - forged, expired or missing header;
  - another user's id;
  - the admin's id (maps to no user);
  - an unlinked owner;
  - a Household agent.
- [ ] T004 [US1] Use `chat_access` in `relay::chat()` before forwarding. On a refusal, write the audit row (data-model.md) and answer 403 with the contract's body (contracts/relay.md). Issue the live view only on a forwarded chat. Test with a gateway test harness: a refused request never reaches a fake upstream, and its audit row has no content.
- [ ] T005 [US1] Unit tests first (`FakeHttp`), then in `crates/sesh-cli/src/webui.rs`:
  - `list_users` (`GET /api/v1/users/`);
  - `set_model_grants` (`POST /api/v1/models/model/access/update`);
  - `sync()`, which resolves the links (case-insensitive email), returns whether `users.toml` changed, and sets the grants per data-model.md's Model grants table.

  Tests: a refused sign-in names the status and no value; a missing account clears the id; two accounts with one email leave the user unresolved and are reported as ambiguous; a personal agent with an unlinked owner gets no grants.
- [ ] T006 [US1] In `deploy/compose.yaml`, set `BYPASS_MODEL_ACCESS_CONTROL: "False"` and `BYPASS_ADMIN_ACCESS_CONTROL: "False"` (research R1). Call `webui::sync` in `crates/sesh-cli/src/up/mod.rs` right after Open WebUI starts, saving `users.toml` when it changed, and add the report lines (contracts/cli.md). Update the up unit test for the call order.
- [ ] T007 [US1] Stack test, in `agent_stack` (`crates/sesh-cli/tests/stack/agent.rs`, research R7), written before T003–T006 are complete:
  - ana and ben, each linked, with Open WebUI accounts made by the harness;
  - a personal agent each;
  - the model lists (each person's own agent plus `agent-main`; the admin sees neither person's);
  - each chats with their own;
  - ben and the admin are refused with 403 on ana's agent, the stub sees no request, and the audit has both refusals with no content;
  - after unlink and `sesh up`, ana's agent is gone from her list and refused;
  - the Household agent still works.

## Phase 4: User Story 2 - new agents are personal (P1)

- [ ] T008 [US2] Unit tests first, then:
  - remove `personal_runtime_guard` from `crates/sesh-cli/src/agent.rs` and `crates/sesh-cli/src/up/mod.rs`;
  - make `--owner` required in `crates/sesh-cli/src/main.rs`, with the users listed when it's missing (contracts/cli.md);
  - add the not-linked hint to `agent add`'s reply.

  Tests: no owner is refused, naming the users; a personal runtime is accepted; `sesh up` preflight accepts it.
- [ ] T009 [US2] Add `--owner household` to every stack test and eval path that adds an agent (`crates/sesh-cli/tests/stack/*.rs`, `crates/sesh-cli/src/eval`), and to every doc example. No other change (SC-004).

## Phase 5: User Story 3 - links are visible and checked (P2)

- [ ] T010 [US3] Unit tests first, then in `crates/sesh-cli/src/user.rs` and `main.rs`: `user add --email`, `user link`, `user unlink`, and `user list`'s link column (contracts/cli.md). Tests: a duplicate email is refused, naming the other user; a changed email clears the id.
- [ ] T010a [US3] Unit test first, then `user::remove` refuses a user who still owns agents, naming them (FR-008).
- [ ] T011 [US3] Unit tests first, then the `webui-links` doctor check in `crates/sesh-cli/src/doctor/mod.rs` (research R5): each warning names the user and the fix, a refused sign-in fails, and the check is skipped with no runtime agents.

## Phase 6: Polish

- [ ] T012 Docs:
  - `docs/architecture/solutions-architecture.md`: the chat relay's owner check, links, and Open WebUI grants (the diagram is unchanged);
  - `AGENTS.md`: `--owner` required, `sesh user link`, the relay check;
  - `README.md`: the quickstart's steps;
  - `specs/015-policy-core`: this prerequisite is met.
- [ ] T013 `make check`. Run `make stack-test STACK_TESTS=agent_stack` if time allows; otherwise CI runs the stack tests. Then open the PR.

## Dependencies

- T001 and T002 come first.
- **US1:** T003 → T004; T005 → T006. T007 is written first and passes after T004 and T006.
- **US2:** T008 can run in parallel with US1. T009 follows T008.
- **US3:** T010 and T011 follow T002 and T005.
- T012 and T013 come last.
