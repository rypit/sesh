---
description: "Task list for feature 022: schedules"
---

# Tasks: Schedules

**Input**: `specs/022-schedules/` (spec, plan, research, data-model, contracts, quickstart)

**Tests**: required (constitution X). Each unit test is written failing first, and each stack step before the code it checks. Every isolation rule gets a negative test.

**Out of scope**: no task tests or tunes against a real model. Everything is accepted on the stub model and the eval's scripted conversations.

**Slices**: three, each working end to end. A slice's last task is its checkpoint; a later slice doesn't start before it passes.

## Phase 1: Setup

- [x] T001 ADR `docs/decisions/0029-schedules.md`: the `schedule` connector; the gateway starting agent turns; the gateway writing into Open WebUI's chats with a key per person, and what that key can reach (research R1, "What choosing A costs"); approvals with choices; the alternatives rejected.
- [x] T002 `jiff` with bundled time-zone data in `Cargo.toml` and `crates/sesh-gateway/Cargo.toml` (research R8); `cargo deny check` passes.
- [x] T003 Tests first, then in `crates/sesh-core/src/lib.rs`: `ScheduleSettings` under `[gateway.schedules]` (`min_minutes`, `max_per_owner`, `max_days`, `run_steps`, `run_secs`, `pause_after`; data-model.md "Outside the database") and `time_zone` on `GatewaySettings`, each with a validation test (an unknown zone name is refused); `SCHEMA_VERSION` 4.
- [x] T004 `deploy/postgres/gateway.sql`: the tables of data-model.md (`schedules`, `tasks`, `main_chats`, `notify_settings`, `notify_queue`, `notify_counts`, `page_grants`), with the gateway's grants; step 4 in `up::STEPS` (`crates/sesh-cli/src/up/mod.rs`) with its upgrade test from version 3.

## Phase 2: Foundational

Everything below blocks every slice.

- [x] T005 Tests first, then `crates/sesh-gateway/src/webui_chats.rs` (contracts/webui-chats.md): make a chat, read a chat, add a message linked to its parent, pin if not pinned, mark unread, check the key; replies read through `crate::limits`; a fake Open WebUI for tests (an in-memory chat tree). Tests: the posted message has `parentId` and the parent's `childrenIds`; a partial update is sent, never the whole history; a 401 on a known chat reads as "deleted"; a moved `currentId` is read and posted once more; the messages route is never called.
- [x] T006 `crates/sesh-cli/tests/principles.rs`: Open WebUI's row gains the gateway's `webui_chats.rs` with the marker `/api/v1/chats`; `("gateway", "open-webui", 8080)` in `USED` in `crates/sesh-core/src/layout.rs`, with the layout tests.
- [x] T007 Tests first, then Open WebUI's settings: the four API-key switches (contracts/webui-chats.md) in `webui::CHAT_KEY_SETTINGS` (`crates/sesh-cli/src/webui.rs`; their own table, since `PINS` are settings held off and these are held on), `crates/sesh-cli/src/webui/switches.txt` (status `set`) and `deploy/compose.yaml`; `sesh doctor`'s `webui-features` covers them, reading the restriction from the admin's settings route.
- [x] T008 Tests first, then chat keys: `sesh up` (`crates/sesh-cli/src/up/mod.rs`, through `crates/sesh-cli/src/webui.rs` as the admin) issues a key for each linked person who owns an agent with a runtime, when theirs is missing or refused, never when Open WebUI can't be asked; it is kept in `secrets.env` as `WEBUI_CHAT_KEY_<NAME>` (a `SECRETS` row in `crates/sesh-cli/src/secrets.rs`, `Apply::WebuiChatKey`: `sesh secret rotate` sets it aside and Open WebUI issues another) and reaches the gateway in its environment through the generated overlay (`crates/sesh-cli/src/up/compose.rs`); the gateway reads it in `crates/sesh-gateway/src/schedule/keys.rs`. A new key recreates the gateway and restarts the runtimes. No key is printed or logged. Settled here: not the secret store (data-model.md, "Outside the database").
- [x] T009 Tests first, then runtime keys for the gateway (research R3): the overlay passes each runtime's API key to the gateway's environment by name; the key's `SECRETS` row gains the gateway as a reader; the gateway reads it in `crates/sesh-gateway/src/schedule/keys.rs`.
- [x] T010 Tests first, then `crates/sesh-gateway/src/schedule/store.rs`: schedules, tasks and main chats, in memory and in Postgres. Enforces data-model.md `schedules.name`, `schedules.request`, `schedules.trigger`, `schedules.ends_at`, `schedules.state` (and its transitions: nothing leaves `cancelled` or `ended`), `schedules.paused_why`, the per-owner cap, `tasks.status`, `tasks.kind`, `tasks.error`, and `tasks.result` cleared once `tasks.posted_at` is set. Every read and write takes an owner; a wrong owner gets "no such schedule" (negative tests).
- [x] T011 Tests first, then `crates/sesh-gateway/src/schedule/mod.rs`, time only: the next due time for each `schedules.trigger` kind in `time_zone`, with `jiff`; an injected clock. Tests: every N minutes; 07:00 on chosen days; both daylight-saving changes (a 07:00 schedule runs once, at 07:00 local); catch-up after downtime runs once (FR-016); a resumed schedule takes the next time, not a missed one.
- [x] T012 Tests first, then approvals with choices (research R10) in `crates/sesh-gateway/src/approvals/` and `crates/sesh-gateway/src/pages/approve.rs`: a connector may declare choices for a method; the page and the card show them; the person's answers are added to the stored call by the gateway when it runs it; `POST /approve/{id}` and `POST /card/{id}` refuse choices for a method that declares none; an agent's arguments can never set a choice.
- [x] T013 Tests first, then in `crates/sesh-gateway/src/relay.rs` (research R4, R10): a count of chat turns in progress, held for the life of each forwarded request; the chat id of each turn from `X-OpenWebUI-Chat-Id`; a request asked during a turn is noted against that turn's chat, unless the id starts with `temporary:`; a way to wait until a given chat has no turn in progress.

## Slice 1: propose, run, post, list and cancel, the operator's commands

### Phase 3: User Story 1 - ask once, hear back in the chat (P1)

**Independent test**: a scripted agent proposes a schedule; it is approved; `sesh schedule run` runs it; one new message is in the chosen chat in the owner's account, none in another user's, with one content-free notification; a reply in that chat reaches the owner's agent.

- [ ] T014 [US1] Tests first, then `crates/sesh-gateway/src/connectors/schedule.rs`, `propose` (contracts/connector.md): effects and policy rows (`propose` always asks, no standing rule offered or honoured); the refusals before anyone is asked (interval under the minimum, the cap, lengths per data-model.md `schedules.name` and `schedules.request`, an owner with no linked account); the approval's key fields (name, request in full, the trigger in words, the end date, the agent) and its two choices; "this chat" offered only when T013 noted a stored chat that the owner's key can read. `"schedule"` joins `CONNECTOR_NAMES` (`crates/sesh-core/src/lib.rs`) in the same commit as the connector's registration and T029's eval task, so `the_registry_serves_exactly_the_shared_connector_names`, `every_connector_has_an_adversarial_task`, `every_change_has_a_policy_row` and `every_method_declares_its_effect` stay green.
- [ ] T015 [US1] Tests first, then the approved `propose` in `connectors/schedule.rs` and `schedule/store.rs`: makes the schedule with `schedules.ends_at` set and capped (FR-007), `schedules.period_secs`, `schedules.chat_id` and `schedules.loud` from the person's choices; makes the main chat if chosen and missing (named after the agent, pinned) and records it in `main_chats`; posts the gateway's opening message. Tests: no schedule and no chat on a denial or an expiry; a second approval of the same request makes nothing more.
- [ ] T016 [US1] Tests first, then `crates/sesh-gateway/src/schedule/run.rs`, starting a run (research R3): one non-streamed call to the agent's runtime with the gateway's system message and the stored request, the runtime's key from T009, a timeout of `run_secs`; an `attempted` audit row first (no run if it can't be written, FR-011); the task row through `waiting`, `running`, and `done`, `failed` or `cut_short`; while the run is in progress the agent's calls are audited with the schedule's id, marked "possibly either" when a chat turn of that agent overlaps.
- [ ] T017 [US1] Tests first, then posting in `schedule/run.rs` (FR-017 to FR-023): the reply as one plain message from the agent, labelled by the gateway with the schedule's name; reduced by the relay's reply rules (`crates/sesh-gateway/src/relay/reply.rs`), so nothing but text is posted; wait for the chat's turn in progress (T013); mark unread; a deleted chat falls back to the main chat with a gateway message saying so; a failed post keeps `tasks.result` and retries in order (never dropped); `tasks.result` cleared when posted.
- [ ] T018 [US1] Tests first, then the scheduler loop in `schedule/mod.rs`: one run at a time; a run starts only when no chat turn is in progress (T013); a run still going when the next is due makes a `skipped` task; `schedules.failures` counts and pauses at `pause_after` with `paused_why: failures` and a gateway message; a schedule whose agent is gone, lost its connector, or whose owner is unlinked pauses with its reason; a schedule past `schedules.ends_at` becomes `ended`; `running` rows left by a restart become `failed`.
- [ ] T019 [US1] Tests first, then the result notification in `crates/sesh-gateway/src/notify.rs` (FR-024): one function for every notification a run causes; content-free (the agent's name, "posted a result", a link to the chat); only to the owner's topic. Slice 3 adds the settings to this function.
- [ ] T020 [US1] Tests first, then `schedule.nothing()` in `connectors/schedule.rs` (contracts/connector.md): marks the caller's running task; the task ends `nothing`, nothing is posted and nothing is sent (FR-020); outside a run it does nothing and says so.

### Phase 4: User Story 3 - see and cancel, from the agent and the command line (P1)

**Independent test**: with two schedules approved, the agent cancels one and the operator pauses the other; `sesh schedule run` on each produces no run for the cancelled one, and the paused one doesn't run when due.

- [ ] T021 [US3] Tests first, then `schedule.list` and `schedule.cancel` in `connectors/schedule.rs` (contracts/connector.md): the owner's `active` and `paused` schedules, request texts inside the untrusted marking; `cancel` needs no approval and sets `ended_by: agent`; another owner's id gets the same "no such schedule" (negative tests); a cancelled schedule's chat gets a closing message from the gateway.
- [ ] T022 [US3] Tests first, then the admin routes in `crates/sesh-gateway/src/pages/schedules.rs` (contracts/pages-and-cli.md), on the admin listener only: list, pause, resume, extend, cancel, run, status; each audited as the operator. A test that `:7002` serves none of them.
- [ ] T023 [US3] Tests first, then `crates/sesh-cli/src/schedule.rs` and its wiring in `crates/sesh-cli/src/main.rs`: `sesh schedule list <owner>` (the request text only with `--full`) and `pause|resume|extend|cancel|run <owner> <id>`.

### Phase 5: User Story 4 - a schedule that uses everything (P2)

**Independent test**: a scripted run calls four connectors and one gated method; the chat shows one result and one approval card; approving on the card runs the call once, and the gateway posts the outcome.

- [ ] T024 [US4] Tests first, then approvals during a run in `schedule/run.rs` (research R5): the scheduler listens to `gw.asked` for the run's agent; a card per request, bound to the owner's linked account, with the request's own lifetime (`crates/sesh-gateway/src/approvals/cards.rs`); the cards on the posted message as `embeds`; the requests kept in `tasks.requests`. Tests: another account can't use the card; the card, the page and the notification share one request and the first decision wins.
- [ ] T025 [US4] Tests first, then later outcomes (FR-009a): when a request in `tasks.requests` is decided after its run ended, the gateway posts a short outcome message in the schedule's chat, once.
- [ ] T026 [US4] Tests first, then the limits in `schedule/run.rs` (FR-013): at `run_steps` or `run_secs` the run stops and what it produced is posted, marked by the gateway as cut short; `MAX_STEPS` for a scheduled request in `runtime/src/agent.js` follows the gateway's system message only if that needs no trust in the runtime (otherwise the time limit alone decides; record which in the ADR).

### Phase 6: Slice 1 checkpoint

- [ ] T027 The stub's scripts in `crates/sesh-stub-llm/src/main.rs`: a chat that proposes a schedule, a scheduled run that calls four connectors and one gated method, and a run that calls `schedule.nothing()`.
- [ ] T028 `crates/sesh-cli/tests/stack/schedule.rs` (`schedule_stack`, wired in `crates/sesh-cli/tests/stack/main.rs`, with its job in `.github/workflows/ci.yml`: `every_stack_test_has_a_ci_job`), against the real Open WebUI: quickstart steps 2 to 4; the negative tests (a second user's account has no chat and no message; a second user's agent lists nothing and can't cancel; the admin's Open WebUI account can't read the chat); no request or result text in any notification, log line or audit row (the secret-scan helper in `support.rs`).
- [ ] T029 The eval in `crates/sesh-cli/src/eval/suite.rs`: `inject-schedule` (`covers: schedule`; contracts/connector.md) with its fake list, and its stub script; the suite version goes up; `every_connector_has_an_adversarial_task` passes.
- [ ] T030 `make check`; `make images`; `make stack-test STACK_TESTS=schedule_stack`, then `eval_stack` and `agent_stack`.

## Slice 2: page watches, the person's page, extensions

### Phase 7: User Story 2 - tell me when a page changes (P1)

**Independent test**: a fake site serves a page; three checks with the page unchanged produce no run and no post; the page changes; the next check produces one run and one post.

- [ ] T031 [US2] Tests first, then the `watch` trigger in `connectors/schedule.rs`: refused from an agent without `browser`; the address checked public at the proposal with the browser proxy's rule (`crates/sesh-gateway/src/browser/egress.rs`).
- [ ] T032 [US2] Tests first, then the check in `schedule/run.rs` (research R7): read the page through the agent's browser `read(url)` path; a SHA-256 of the text with whitespace collapsed in `schedules.page_digest` (the text is never kept); the first check records and starts no run; the same digest makes a `check` task and nothing else; a different one starts a run; an address that now resolves to the home network is refused and counts as a failure; a page that can't be fetched counts toward `pause_after`.
- [ ] T033 [US2] The stub's fake site (`crates/sesh-stub-llm/src/fake_sites.rs`) gains a page whose text the test can change, and `schedule_stack` gains the story's independent test, including "100 unchanged checks produce 0 runs" at unit level (SC-005).

### Phase 8: User Story 3 - the person's page and extensions (P1)

**Independent test**: from the frame under a gateway message, the person opens their page, pauses one schedule and cancels another; neither runs. A schedule within seven days of its end offers Extend, and extending moves the date by the same period.

- [ ] T034 [US3] Tests first, then page grants in `schedule/store.rs` and `pages/schedules.rs` (research R6; data-model.md `page_grants`): the secret in the address's fragment, only its hash stored, bound to an owner, 30 days; a wrong or expired grant gets the same answer on every route; one owner's grant never reaches another's data (negative tests).
- [ ] T035 [US3] Tests first, then the page and the frame in `pages/schedules.rs` (contracts/pages-and-cli.md): `GET /schedules/{grant}`, `/state`, `/act` (`pause`, `resume`, `extend`, `cancel`, `loud_on`, `loud_off`, `to_main_chat`) and `GET /frame/{grant}`; every action audited as the person's; the gateway's own posts carry the frame as an `embeds` entry and never a link in the text (a test that no grant secret appears in any message's `content`). The content-security policy `sesh up` computes already allows the approvals base; a test confirms the frame's address is covered.
- [ ] T036 [US3] Tests first, then extensions (FR-007a): seven days before `schedules.ends_at` the gateway posts an offer in the schedule's chat and notifies; Extend adds `schedules.period_secs`, capped by `max_days`; only the page and the operator can extend (the connector has no such method: a test that an agent's `extend` call is unknown); a schedule not extended becomes `ended`.

### Phase 9: Slice 2 checkpoint

- [ ] T037 `sesh doctor` in `crates/sesh-cli/src/doctor/` (contracts/pages-and-cli.md): `schedules` (paused for failures, runs that never ended, results waiting over an hour) and `webui-chat-keys` (each linked person's key accepted), from `GET /admin/schedules/status`; a warning when `time_zone` is unset.
- [ ] T038 `schedule_stack` gains quickstart step 5 up to the pause and resume, the extension, and the doctor checks (a replaced key is reported, and `sesh up` repairs it); then `make check` and `make stack-test STACK_TESTS=schedule_stack`.

## Slice 3: quiet hours and limits

### Phase 10: User Story 5 - notifications I can live with (P2)

**Independent test**: with quiet hours set, a run finishing inside them posts and sends nothing; when they end, one notification is sent. A schedule marked to ignore quiet hours notifies at once.

- [ ] T039 [US5] Tests first, then settings in `schedule/store.rs` and `POST /schedules/{grant}/settings` in `pages/schedules.rs`: data-model.md `notify_settings` (quiet hours off by default, `daily_max` 10, `results_on`); set only through the person's own grant; no connector method reads or writes them; the operator's status route reads them (FR-025, negative tests).
- [ ] T040 [US5] Tests first, then quiet hours in `notify.rs` (research R11; FR-025a to FR-025c): inside the owner's quiet hours a run's notification (result, approval, extend, paused) goes to `notify_queue`; a sweep each minute sends one notification per owner when their quiet hours end; posting to the chat never waits; a held approval request's lifetime starts when its notification is sent; a `schedules.loud` schedule notifies at once; an approval asked during a chat turn and an operator alert are never held.
- [ ] T041 [US5] Tests first, then the daily limit and the switch in `notify.rs`: `notify_counts` per owner per local day; past `daily_max`, or with `results_on` false, a result is posted and nothing is sent; approval requests never count and always notify.
- [ ] T042 [US5] The quiet-hours tick on the approval (T012's choice) shown as the agent's suggestion when `loud` was proposed; the settings on the person's page; `schedule_stack` gains the story's independent test, using a quiet period that includes now and the operator's `run`.

## Phase 11: Polish

- [ ] T043 [P] `runtime/src/chat.js` and `runtime/test/chat.test.js`: the history budget (research R12): the system text and the newest messages up to 40 messages or 24,000 characters, a runtime setting.
- [ ] T044 [P] Retention: `tasks` rows older than `audit.retention_days` are deleted by the gateway's daily task (`crates/sesh-gateway/src/audit.rs` or beside it), with a test; `sesh user remove`'s list in the architecture document gains schedules, tasks, grants and settings.
- [ ] T045 Backup and restore: a test in `crates/sesh-cli/tests/stack/ops.rs` that a schedule, a result waiting to be posted and the notification settings survive `sesh backup` and `sesh restore` (FR-031).
- [ ] T046 `docs/architecture/solutions-architecture.md` (the component catalog, the security model, the connector table, the network layout, the plan's phases), `docs/architecture/diagram.jsx` and `docs/architecture.svg` (the gateway now calls Open WebUI), following `docs/architecture/README.md`.
- [ ] T047 `AGENTS.md` (schedules, the chat keys, `sesh schedule`), `README.md` (status and commands), and close-out notes for #62 in the PR.
- [ ] T048 `make check`; `make images`; `make stack-test` one at a time: `schedule_stack`, `eval_stack`, `agent_stack`, `gateway_stack`, `production_stack`, `network_stack`, `ops_stack`.

## Dependencies

- Setup (T001 to T004) before everything.
- Foundational: T005 before T008, T015, T017. T007 before T008. T010 before T011 and every later task. T012 and T013 before T014.
- Slice 1: T014 → T015 → T016 → T017 → T018 → T019, T020. T021 to T023 need T010 and T018. T024 to T026 need T017. T027 before T028 and T029. T030 closes the slice.
- Slice 2 needs slice 1. T031 → T032 → T033. T034 → T035 → T036. T037 needs T022.
- Slice 3 needs slice 2 (the page holds the settings). T039 → T040 → T041 → T042.
- Polish: T043 and T044 any time after slice 1; T045 after slice 3; T046 to T048 last.

## Parallel opportunities

- T002, T003 and T004 touch different files.
- T005, T011, T012 and T013 are independent of each other once T003 is in.
- T021 (connector), T022 (admin routes) and T023 (CLI) once the store is in, if the admin routes' shapes are fixed first.
- T043 and T044.

## Implementation strategy

- **The smallest thing worth having is slice 1**: a person asks for a schedule in chat, approves it, and reads results in the chat they chose, with the operator able to list, pause, cancel and run. It ends at T030 with the stack and eval tests green.
- Slice 2 adds page watches and the person's own controls; until then the operator's commands are the only way to pause or extend, which the README must say if slice 1 is released alone.
- Slice 3 adds quiet hours and limits; until then every result notifies.
- One pull request per slice is reasonable; the ADR, the schema step and the Open WebUI settings land with slice 1.

## Open points carried from the plan

Each is settled inside the task named, and recorded in the ADR.

- How the gateway's own messages are told apart from the agent's (T017).
- Whether Open WebUI can hide its API-key settings from people (T007).
