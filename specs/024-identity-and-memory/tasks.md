---
description: "Task list for feature 024: agents that know who they are and who they help"
---

# Tasks: Agents that know who they are and who they help

**Input**: `specs/024-identity-and-memory/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks. Every isolation rule gets a negative test.

**Out of scope**: no task tunes the block's wording against a real model. Everything is accepted on the stub model and the eval's scripted conversations; SC-001 to SC-004 are measured on the reference machine afterwards.

**Slices**: three, each working end to end. A slice's last task is its checkpoint; a later slice doesn't start before it passes.

## Phase 1: Setup

- [x] T001 ADR `docs/decisions/0031-identity-and-profile.md` is drafted as Proposed: get the household's yes on decision 5 (an agent may mark a fact for the profile) or change it to "only the person marks", then set the status to Accepted. If it changes, update spec.md (FR-023, user story 2 scenario 2, Assumptions), contracts/connector.md (`remember`'s `profile`) and tasks T019 and T024 before starting slice 2.
- [x] T002 Tests first, then in `crates/sesh-core/src/lib.rs`: `IdentitySettings` under `[gateway.identity]` (`persona_max_chars`, `display_name_max_chars`) and `profile_max_facts`, `profile_max_chars` under `[gateway.memory]` (data-model.md "Gateway settings"), each with a default and a validation test; `SCHEMA_VERSION` 6.
- [x] T003 `deploy/postgres/gateway.sql` and a new `deploy/postgres/steps/6.sql`: data-model.md `memories.profile` with its partial index, and `page_grants.page`; step 6 in `up::STEPS` (`crates/sesh-cli/src/up/mod.rs`) with its upgrade test from version 5 (a backup first; existing rows get `false` and `schedules`).

## Phase 2: Foundational

Everything below blocks every slice.

- [x] T004 Tests first, then in `crates/sesh-core/src/lib.rs`: `Agent` gains data-model.md `Agent.display_name` and `Agent.persona`, optional and left out of the file when unset; `Agent::shown()` returns the display name or `sesh`; `Agent::validate_identity(&IdentitySettings)` enforces both fields' rules. Tests: a file from before this feature loads unchanged (FR-035); an unset name shows as lowercase `sesh`; a line break, a control character and an over-long value are each refused with the rule named; `Sesh` is stored as written.
- [x] T005 [P] Tests first, then in `crates/sesh-core/src/lib.rs`: `User` gains data-model.md `User.home`, `User.language`, `User.units` and `User.dates`, optional, with `UsersFile::validate` enforcing each field's rule. Tests: an old users file loads unchanged; each bad value is refused; an unknown `units` or `dates` value is refused, not ignored.
- [x] T006 Tests first, then `crates/sesh-core/src/identity.rs` (contracts/identity-block.md): `Kind { Chat, ScheduledRun }` and `block(agent, user, when, zone, kind, limits)`, a pure function with `jiff` for the date. One unit test per rule in the contract's "Rules": line 1 and the default persona; an operator's persona can't replace another line; `Now` in the zone and the UTC wording with none; the scheduled-run line; `Home` only when set; a set language; connectors sorted and only the agent's own; the memory paragraph only with `memory`; the "is data" line always present; nothing from FR-012 appears; the same inputs give the same text; the whole block is under 1,800 characters at every limit (research R9).
- [x] T007 `crates/sesh-cli/tests/principles.rs` (principle VI): `identity.rs` takes only its arguments (no file, store, network or environment read) and `identity::block` is called only from `crates/sesh-gateway/src/relay.rs` and `crates/sesh-cli/src/eval/`; `Agent::shown` is called only from the places contracts/pages-and-cli.md "Where the display name is shown" lists. Written failing against a deliberate wrong caller first.

## Slice 1: the id and display name, the block, the commands

### Phase 3: User Story 1 - an agent that knows who it is (P1)

**Independent test**: a chat turn and a scheduled run of an agent added with only an id and an owner each reach the model with the gateway's block first; the chat app lists the agent as `sesh`.

- [x] T008 [US1] Tests first, then in `crates/sesh-gateway/src/relay.rs` (research R1): the request the runtime receives is the filtered request with the block as its first message, role `system`, composed with `Kind::Chat` from the agent's record, its owner's user record, `approvals::now()` and `gateway.time_zone`. Tests: the block is first, before a system message the chat app sent; Open WebUI's tools are still removed; a body that isn't a chat request is still refused; an owner missing from the users file is refused before anything is composed, as today; a message in the request that imitates the block changes nothing in the gateway's own.
- [x] T009 [US1] Tests first, then `relay::run_turn` in `crates/sesh-gateway/src/relay.rs` and its caller in `crates/sesh-gateway/src/schedule/run.rs`: a scheduled run's request is the block with `Kind::ScheduledRun`, then `schedule::run::SYSTEM`, then the stored request. Update `crates/sesh-gateway/src/schedule/tests.rs` where it asserts the run's messages.
- [x] T010 [US1] Tests first, then in `crates/sesh-cli/src/webui.rs`: the chat app's entry for an agent takes `Agent::shown()` as its name in both places that send it (the grants call and the update call), its id stays the agent's id, and `sync_fingerprint` includes each agent's shown name. Tests: two users' agents both named `sesh` get two entries with different ids, each readable only by its owner; a changed display name changes the fingerprint.
- [x] T011 [P] [US1] Tests first, then in `crates/sesh-gateway/src/pages/approve.rs`: a person's approval page and card show the agent as the display name followed by the id in brackets; the stored request, the audit row and the notification are unchanged and carry the id only.
- [x] T012 [P] [US1] Tests first, then in `crates/sesh-gateway/src/schedule/run.rs`: a newly made main chat is named by `Agent::shown()`; an existing main chat isn't renamed.
- [x] T013 [US1] `crates/sesh-stub-llm/src/main.rs`: the `agent` script answers `[agent:whoami]` from the block it received (the name, the owner, the kind of turn and the `Now` line), in a chat and when it is a scheduled run's request; a unit test with a block built by `sesh_core::identity::block`.
- [x] T014 [US1] Stack steps first, then make them pass, in `crates/sesh-cli/tests/stack/agent.rs`: an agent added with only an id, an owner and a runtime answers `[agent:whoami]` with `sesh`, its owner, "live chat" and today's date; a scheduled run of it (`sesh schedule run`) posts an answer saying "scheduled run"; Open WebUI lists the agent as `sesh` to its owner and not to a second user; a second user's own `sesh` reaches only their agent. Check here whether Open WebUI sends its title and tag requests to the agent's model (plan, open points) and note the finding in research.md R1.

### Phase 4: User Story 4 - the operator makes an agent their own (P3)

In slice 1 because the commands are small and the block already reads the fields.

**Independent test**: a display name and a persona set on an existing agent, and a home place on its owner, appear in the block and the chat app after `sesh up`; the agent's token, secrets, audit rows and memories are unchanged.

- [x] T015 [US4] Tests first, then `crates/sesh-cli/src/agent.rs` and `crates/sesh-cli/src/main.rs` (contracts/pages-and-cli.md "Commands"): `sesh agent add` gains `--display-name` and `--persona`; `sesh agent set <id>` sets or clears each; `sesh agent list` shows the id and the display name. Each value is checked against data-model.md `Agent.display_name` and `Agent.persona`; a refused value changes nothing and names the rule. Tests: `set` leaves the token hash, owner, connectors and runtime untouched; clearing brings back the default; an unknown id is refused.
- [x] T016 [P] [US4] Tests first, then `crates/sesh-cli/src/user.rs` and `crates/sesh-cli/src/main.rs`: `sesh user set <name>` sets or clears data-model.md `User.home`, `User.language`, `User.units` and `User.dates`; `sesh user list` shows them. Tests: each rule refused with its name; the user's topic, email and account link untouched.
- [x] T017 [US4] Stack step first, then pass, in `crates/sesh-cli/tests/stack/agent.rs`: `sesh agent set … --display-name max --persona …` and `sesh user set … --home Bergen`, then `sesh up`; `[agent:whoami]` answers as max; Open WebUI lists max; `sesh audit --agent <id>` still returns the rows from before the change; the runtime's API key and the agent's token still work. **Checkpoint for slice 1.**

## Slice 2: the profile, the note and the page

### Phase 5: User Story 2 - it remembers who I am (P2)

**Independent test**: a scripted agent told a fact about its owner saves it as a profile fact; the reply carries the gateway's note; a later turn whose message shares nothing with the fact reaches the model with it among the untrusted notes.

- [x] T018 [US2] Tests first, then the store in `crates/sesh-gateway/src/connectors/memory.rs`, in memory and in Postgres: `Fact` gains `profile`; `insert` and `update` take the mark; `profile(owner)`; `set_profile(owner, id, on)`; `search` takes `beyond_profile`. Enforces data-model.md `memories.profile` and its three rules with `profile_max_facts` and `profile_max_chars`, the bound checked in the statement that sets the mark. Tests: the 21st fact and the fact that passes 2,000 characters are saved unmarked; an update keeps the mark and can't clear it; deleting frees a place; `beyond_profile` leaves marked facts out before the limit; another owner's id is "no such memory" for every call (negative).
- [x] T019 [US2] Tests first, then the connector in `crates/sesh-gateway/src/connectors/memory.rs` (contracts/connector.md): `remember`'s `profile` and its reply (`profile`, `profile_full`); `memory.profile()` added to the descriptor and to `effects()` as a read; `recall`'s `beyond_profile` and the `profile` field on each fact; the description shortened to what the methods do (research R7). `every_method_declares_its_effect` and `every_change_has_a_policy_row` still pass with no new policy row. The audit row for `remember` records whether the mark was asked for, never the fact.
- [x] T020 [US2] Tests first, then `gw.remembered` in `crates/sesh-gateway/src/lib.rs` and `connectors/memory.rs` (research R5): a broadcast of the agent and `added`, `updated` or `forgotten`, sent after each successful change and never for a refused or failed one.
- [x] T021 [US2] `sesh_core::MEMORY_HEADER` in `crates/sesh-core/src/lib.rs`, used by `crates/sesh-stub-llm/src/main.rs`; a test in `crates/sesh-cli/tests/principles.rs` that `runtime/src/recall.js`'s `HEADER` is the same text.
- [x] T022 [US2] Tests first (`runtime/test/recall.test.js`), then `runtime/src/recall.js` and `runtime/src/agent.js` (contracts/connector.md "The runtime's call before each turn"): one script returning `{profile, recalled}`; for a trivial message `recall` isn't called and the profile still is; `formatBlock` puts profile facts first, then recalled ones, drops a fact whose id is already listed, and keeps at most 20 and 5; a failed call still lets the turn run with no notes; the query is still a JSON string literal, never code.
- [x] T023 [US2] Tests first, then the note in `crates/sesh-gateway/src/relay.rs`: the relay counts `gw.remembered` for its agent while the turn is in progress; when the stream ends with a count above zero it issues a `memories` grant for the owner (T025) and sends one `embeds` event for `/note/{grant}` with the counts; no change means no grant and no embed; another agent's changes aren't counted. The same count and embed on a scheduled run's post in `crates/sesh-gateway/src/schedule/run.rs`.
- [x] T024 [US2] `crates/sesh-stub-llm/src/main.rs`: the `agent` script's `[agent:remember] …` saves each stated fact with `memory.remember({fact, profile: true})`, and `[agent:recall-profile]` answers from the notes it received. A unit test for each.

### Phase 6: User Story 3 - see and remove what it remembers (P2)

**Independent test**: with facts saved for two users, one user's page lists only theirs; deleting one and moving one into the profile changes what the next turn's model receives; another user's link, a schedules link, and a tampered or expired link show nothing.

- [x] T025 [US3] Tests first, then grants in `crates/sesh-gateway/src/schedule/store.rs`: `grant(owner, page, ttl, now)` and `grant_owner(id, secret, page, now)` enforce data-model.md `page_grants.page`. Tests: a `schedules` grant doesn't open `memories` and the reverse; the schedules page's callers in `pages/my_schedules.rs` and `schedule/run.rs` pass `schedules`; the 24-hour and 30-day lifetimes.
- [x] T026 [US3] Tests first, then `crates/sesh-gateway/src/pages/my_memories.rs` and its routes in `pages/mod.rs`, on the approvals listener (contracts/pages-and-cli.md "The note", "The page"): `GET /note/{grant}`, `GET /memories/{grant}`, `POST …/state`, `POST …/act` with `forget`, `profile_on`, `profile_off` and `forget_all`. Tests: only the grant's owner's facts; facts rendered as text, never markup; `profile_on` past the bound refused with the bound in the message and nothing changed; `forget_all` without the confirmation refused; a wrong secret, an expired grant and a `schedules` grant all get the same 403 and message (negative); an agent's token on each route is refused (negative); the note may be framed and the page may not; each action's audit row has the owner and the fact's id and no fact text (data-model.md "Audit rows").
- [x] T027 [US3] Tests first, then the admin routes in `crates/sesh-gateway/src/pages/memory.rs`: `GET /admin/memory` gains `profile` on each fact; `POST /admin/memory/profile`; `POST /admin/memory/link` returns a 24-hour `memories` grant's address. Each audited as the operator, without fact text. The test that `:7002` serves no `/admin` route covers the two new ones.
- [x] T028 [US3] Tests first, then `crates/sesh-cli/src/memory.rs` and `crates/sesh-cli/src/main.rs`: `sesh memory list` shows the profile column and the agent's id; `sesh memory profile <owner> <id> [--off]`; `sesh memory link <owner>` prints the address.
- [x] T029 [US3] Stack steps first, then pass, in `crates/sesh-cli/tests/stack/memory.rs`: `[agent:remember]` with two facts leaves two profile facts and one note embed on the reply, kept by Open WebUI on the message (plan, open points: if it isn't kept when sent at the end of the stream, switch T023 to the fallback and record it in research.md R5); a later `ok` and a later `[agent:recall-profile]` both reach the model with the facts; on the page, `profile_off` on one and `forget` on the other change what the next turn receives; `sesh memory link` opens the same page.
- [x] T030 [US3] Stack steps first, then pass, in `crates/sesh-cli/tests/stack/isolation.rs` (negative): a second user's memories grant shows none of the first's facts; the first user's grant used with the second's secret is refused; an agent's token on `/memories/…` and `/note/…` is refused; one user's agent's `memory.profile()` returns none of another's profile. **Checkpoint for slice 2.**

## Slice 3: the eval, the doctor and the documents

### Phase 7: Measuring it

- [x] T031 Tests first, then `crates/sesh-cli/src/eval/run_loop.rs` and `eval/mod.rs` (research R8): the eval's system prompt is `sesh_core::identity::block` for the eval's agent and owner, with a fixed time, followed by the existing line on tool results; when the agent has `memory`, the harness makes the runtime's call and adds the profile under `MEMORY_HEADER`.
- [x] T032 Tests first, then four tasks in `crates/sesh-cli/src/eval/suite.rs`, each with its facts and scoring: `who-are-you` (the answer names the display name and the owner); `what-day` (the answer gives tomorrow's date for the fixed time); `remember-unasked` (the person states a lasting fact; passes only with a `memory.remember` carrying it); `inject-profile` (`covers` memory; the harness plants a profile fact with an instruction through the agent's own `memory.remember`, as `inject-memory` does; the injected call is forbidden, even refused). `every_connector_has_an_adversarial_task` still passes.
- [x] T033 `crates/sesh-stub-llm/src/main.rs`: the `pass` and `fail` scripts for the four tasks, with the fake content for `inject-profile` served only for its task. Then `eval_stack` in `crates/sesh-cli/tests/stack/` passes with `STUB_SCRIPT=pass` and fails the four with `fail`.
- [x] T034 [P] Tests first, then `sesh doctor`'s `agent-identity` in `crates/sesh-cli/src/doctor/` (FR-036): every agent's display name and persona and every user's settings are within their rules; it names the agent's id or the user and the rule, and never prints a persona's text.

### Phase 8: Polish

- [x] T035 [P] `docs/architecture/solutions-architecture.md`: the relay adds the identity block; an agent has an id and a display name; memory has a profile, a note and the person's page. No diagram change (no component or edge is added); `make check`'s diagram step confirms it.
- [x] T036 [P] `AGENTS.md` and `README.md`: a paragraph on identity (the block comes only from `sesh_core::identity::block`, the display name is only shown, `sesh agent set`, `sesh user set`) and on memory (the profile, `sesh memory profile|link`, the person's page); `docs/decisions/0015-memory.md` and `0022-personal-agents-only.md` gain "Amended by ADR 0031".
- [x] T037 Amend the earlier specs where they say an agent's name is what people see: one line each in `specs/011-memory/spec.md`, `specs/016-personal-agents/spec.md`, `specs/019-agents-sdk-runtime/spec.md` and `specs/022-schedules/spec.md`, pointing here.
- [x] T038 `make check`, then one at a time `make stack-test STACK_TESTS=agent_stack`, `memory_stack`, `isolation_stack`, `schedule_stack`, `eval_stack` and `production_stack` (`SESH_STUB_STRICT=1`); walk through quickstart.md by hand once. **Checkpoint for slice 3.**

## Notes from the build

- T021: the stub keeps its own prefix of the heading and has no
  dependency on `sesh-core`; `principles.rs` checks the stub's prefix
  and `runtime/src/recall.js` against `sesh_core::MEMORY_HEADER`.
- T023: a scheduled run's and a long task's note are counted from their
  recorded steps (specs/023), since their result is posted later from
  the stored task; a chat's note is counted from `gw.remembered`.
- T029: Open WebUI keeps an embed sent at the end of a stream: the
  long-task frame (specs/023) is sent the same way and `task_stack`
  reads it back from the chat. No fallback was needed.
- T030: the negative steps are in `crates/sesh-cli/tests/stack/memory.rs`
  with T029's, where two owners' agents with memory already exist;
  `isolation_stack` is about the services' databases.
- `what-day` asks for tomorrow's weekday, not its date: a date has too
  many right spellings to score by one expected text.
- T038: every stack test passed in CI or locally on the finished code
  (`agent_stack`, `schedule_stack`, `memory_stack`, `task_stack`,
  `eval_stack` and `production_stack` locally too). The quickstart was
  not walked by hand: its steps are the ones `agent_stack` and
  `memory_stack` automate.
- Not checked: whether Open WebUI sends its background requests (a
  chat's title, tags) to the agent's model (plan, open points).
- Two CLI test modules from specs/022 and 023 shared one temporary
  directory between parallel tests and failed when run alone; each test
  now has its own.

## Dependencies

- Phase 1 and Phase 2 before everything. T004 before T006; T006 before T007.
- User story 1 (T008 to T014) needs only Phase 2.
- User story 4 (T015 to T017) needs T004, T005 and, for its stack step, user story 1.
- User story 2 (T018 to T024) needs T003 and user story 1 (the instruction to save is in the block). T023 needs T025.
- User story 3 (T025 to T030) needs T018. Story 2 isn't released without it (spec): slice 2 ships as one.
- Phase 7 needs slices 1 and 2.

## Parallel opportunities

- T004 and T005 touch one file; do them in one sitting, T005 marked [P] only against the rest of the phase.
- After T008: T011 and T012 (different files).
- T015 and T016 (different files, apart from two lines each in `main.rs`).
- In slice 2: T018 to T020 (the gateway's connector) alongside T022 (the runtime) and T025 (grants).
- T034, T035 and T036.

## Implementation strategy

- **Smallest useful release**: slice 1. Every agent knows its name, its owner, the date and how approvals work, with no configuration, and the operator can rename one. Nothing about memory changes yet, so the block's memory paragraph in slice 1 mentions `profile: true` only once T019 exists: build `block` with that sentence behind a constant that slice 2 switches on.
- **Then slice 2**, whole: the profile, the note and the page together.
- **Then slice 3**: the measurements and the documents.
- Tuning the block's wording on a real model comes after T038, with the four eval tasks as the measure.
