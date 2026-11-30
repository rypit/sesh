---
description: "Task list for feature 016: personal agents only"
---

# Tasks: Personal agents only (multi-user, no Household)

**Input**: `specs/016-personal-agents/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks.

## Phase 1: Setup

- [x] T001 Amend `.specify/memory/constitution.md` to 2.0.0 (with a sync report): Assistant mode loses the shared Household agent, and principle IV says nothing is shared between users. Write ADR `docs/decisions/0022-personal-agents-only.md` (research R8, R9), covering:
  - the relay's owner check;
  - links by email;
  - Open WebUI's grants as a convenience;
  - the Household's removal;
  - options considered.

  Update specs/015's references (ADR 0023, constitution 2.1.0, no Household exceptions).

## Phase 2: Foundational

- [x] T002 Unit tests first, then in `crates/sesh-core/src/lib.rs`:
  - remove `HOUSEHOLD`;
  - `RESERVED_USER_NAMES = ["gateway"]`;
  - `Agent.owner` with no Household default;
  - `UsersFile::knows` for users only;
  - `User.email` and `User.webui_id`, with their validation;
  - `UsersFile::by_webui_id`;
  - drop `GatewaySettings.ntfy_topic`, with a hint when an old file has it.

  Tests: older users files load; each invalid case is refused; `household` is a valid user name.

## Phase 3: User Story 2 - one owner for everything (P1)

This comes first: every later step assumes no Household.

- [x] T003 [US2] Gateway (research R9), with unit tests updated first:
  - `owners.rs`: a scope for users only, `readable = [owner]`;
  - `connectors/memory.rs`: no `household` field, gate or recall;
  - `connectors/docs.rs`: the owner's documents only, with no Household notice;
  - `connectors/feeds.rs`: the owner's feeds only;
  - `pages/*.rs` and `google.rs`: users only.
- [x] T004 [US2] CLI, with unit tests updated first:
  - `ntfy.rs`, `up/mod.rs`, `secrets.rs`, `secret_cmd.rs`, `init.rs`: no Household topic, `person` account or `NTFY_PERSON_PASSWORD`;
  - `agent.rs` and `main.rs`: `--owner` required and a user, with the guard removed;
  - `up/mod.rs`: preflight stops on an agent whose owner isn't a user (FR-008);
  - `user.rs`: `remove` refuses a user who still owns agents (FR-009);
  - `credential.rs`, `feed.rs`, `memory.rs`, `google.rs`: users only.
- [x] T005 [US2] Eval and fakes: the eval gateway gets user `eval` and its agent is owned by `eval` (`crates/sesh-cli/src/eval/*`). The `household` fixtures in `crates/sesh-stub-llm/src/fake_*.rs` move to `eval`. Suite wording stays where it doesn't name the Household.
- [x] T006 [US2] Stack tests (`crates/sesh-cli/tests/stack/*.rs`): Household agents and data move to users; steps that tested only the shared pool go (research R9).

## Phase 4: User Story 1 - each person chats with their own agents (P1) 🎯 MVP

- [x] T007 [US1] Unit tests first, then `relay::chat_access` in `crates/sesh-gateway/src/relay.rs`, for every row of data-model.md's Chat access table:
  - forged, expired or missing header;
  - another user's id;
  - the admin's id;
  - an unlinked owner.
- [x] T008 [US1] Use `chat_access` in `relay::chat()` before forwarding. On a refusal, write the audit row and answer 403 (contracts/relay.md). Issue the live view only on a forwarded chat. Gateway test: a refused request never reaches a fake upstream, and its audit row has no content.
- [x] T009 [US1] Unit tests first (`FakeHttp`), then in `crates/sesh-cli/src/webui.rs`:
  - `list_users`;
  - `set_model_grants`;
  - `sync()`.

  Tests:
  - a refused sign-in names the status and no value;
  - a missing account clears the id;
  - a duplicate email is ambiguous;
  - an unlinked owner's agent gets no grants.
- [x] T010 [US1] In `deploy/compose.yaml`, set `BYPASS_MODEL_ACCESS_CONTROL` and `BYPASS_ADMIN_ACCESS_CONTROL` to `"False"`. Call `webui::sync` in `up/mod.rs` after Open WebUI starts, saving `users.toml` when it changed, and add the report lines. Update the up unit tests.
- [x] T011 [US1] `agent_stack` (research R7):
  - two linked users with Open WebUI accounts made by the harness, and a personal agent each;
  - the model lists;
  - each chats with their own;
  - ben and the admin are refused with 403, the stub sees nothing, and the audit has the refusals without content;
  - unlink, then `sesh up`, hides ana's agent and refuses her chat.

  The existing chat steps run as the agent owner's account.

## Phase 5: User Story 3 - links are visible and checked (P2)

- [x] T012 [US3] Unit tests first, then in `user.rs` and `main.rs`: `user add --email`, `user link`, `user unlink`, and `user list`'s link column (contracts/cli.md).
- [x] T013 [US3] Unit tests first, then the `webui-links` doctor check (research R5).

## Phase 6: Polish

- [x] T014 Docs:
  - `docs/architecture/solutions-architecture.md` and the diagram's Household labels (`diagram.jsx` and `docs/architecture.svg`, per `docs/architecture/README.md`);
  - `AGENTS.md`;
  - `README.md`.

  Then search the source for "household" (SC-004).
- [x] T015 `make check`, then open the PR and let CI run the stack tests.

## Dependencies

- T001 and T002 come first.
- **US2** (T003–T006) follows T002.
- **US1** follows US2: T007 → T008, and T009 → T010 → T011.
- **US3** follows T009.
- T014 and T015 come last.
