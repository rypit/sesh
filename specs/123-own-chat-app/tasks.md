---

description: "Task list for sesh's own chat app in place of Open WebUI"
---

# Tasks: sesh's own chat app in place of Open WebUI

**Input**: Design documents from `specs/123-own-chat-app/`

**Prerequisites**: plan.md, spec.md, research.md, data-model.md,
contracts/app-api.md, contracts/card-messages.md, contracts/cli.md,
quickstart.md

**Tests**: test-first, as AGENTS.md and the constitution require: each
story's tests are written and seen failing before its code, with a
negative isolation test for each rule. The page's pure modules are
tested with `node --test` and no dependency.

**Done**: every check green on the latest commit of the pull request,
also after a merge with main; a failing or flaky check gets its cause
found, not only a rerun.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: can run in parallel (different files, no dependencies)
- **[Story]**: which user story the task serves (US1 to US11)

## Phase 1: Setup

- [X] T001 Start the tests' Postgres (`make test-db`) and run `make check` on main to know the starting point
- [X] T002 Write ADR 0117 "sesh's own chat app replaces Open WebUI" in `docs/decisions/0117-sesh-has-its-own-chat-app.md` (names specs/123; decisions R1 to R14 of research.md; supersedes ADR 0025, 0062, 0064, 0067 and the Open WebUI part of 0052; amends 0014, 0029, 0036, 0037, 0040, 0068, 0077, 0102 and 0114; what an operator does on upgrade: nothing to carry over, sesh has no users; alternatives: keeping Open WebUI, the gateway serving the page, a framework with a build) and add it to `docs/decisions/README.md`; mark each superseded or amended ADR's status line
- [X] T003 [P] Create `app/` with `index.html`, `style.css`, `manifest.webmanifest`, `icons/` and `js/` holding empty modules named in plan.md, and `app/test/` with one passing `node --test` file; add `node --test app/test` to `make check` in `Makefile`
- [X] T004 Amend `.specify/memory/constitution.md`: principle IV's "the chat's user from Open WebUI's signed header" becomes "the chat's user from the person's sign-in, which the gateway keeps"; the Languages constraint names "the chat app's page scripts, which run in the person's browser and hold no authority (ADR 0117)"; version 4.2.0, Last Amended 2026-12-27; update any check or template that quotes the old words

## Phase 2: Foundational (blocking)

**Purpose**: the chat app's server, the `/api` listener's checks, sign-ins and the core's chats, which every story needs.

- [X] T005 Write failing tests in `crates/sesh-gateway/src/app.rs`: every file under `app/` is in the server's table and the table names no other (research R9); `/` and each file answer with the CSP, `nosniff` and `no-referrer` headers of research R9; a path outside the table is 404; `/api/x` is forwarded to the gateway's chat listener with `X-Sesh-Client` set from the peer and any client-sent `X-Sesh-Client` dropped
- [X] T006 Implement `sesh-gateway app` (`crates/sesh-gateway/src/app.rs`, the `app` command in `crates/sesh-gateway/src/main.rs`) beside `forward`, until T005 passes
- [X] T007 Write failing tests in `crates/sesh-core/src/layout.rs`: networks `app` (`chat-app`, `gateway`) internal and `app-edge` (`chat-app`) for its port; `chat-app` reaches only `gateway:7003`; no service named `open-webui`, `webui-port` or `redis-openwebui` and no network `openwebui-db`, `openwebui-redis`, `models`, `webui-front`, `webui-edge` or `chat`; then change the layout, `SERVICE_DATABASES` and their tests
- [X] T008 Replace the Open WebUI services in `deploy/compose.yaml` with `chat-app` (the sesh image, `command: ["app"]`, read-only, no capabilities, `127.0.0.1:${SESH_APP_PORT:-31337}:8080`, networks `app`, `app-edge`); remove `redis-openwebui`, its volume, the `openwebui` database from `deploy/postgres/gateway.sql`, the router's `models` key and network; update `deploy/eval/compose.yaml`, `deploy/compose.relax.yaml`, the Makefile's compose check variables and `make compose-check` until it passes
- [X] T009 Write failing tests in `crates/sesh-core/src/lib.rs`: `[ports] app` defaults to 31337; `[gateway] app_origins` holds only scheme, host and optional port, and only https off the loopback address; `webui_origins`, `webui_url`, `webui_public_url`, `users[].email` and `users[].webui_id` are refused as unknown keys (built fresh, no alias); then change the settings and the users file
- [X] T010 Write failing tests in `crates/sesh-gateway-core/src/tables.rs` and `crates/sesh-gateway-core/src/signin/tests.rs` for the tables of `data-model.md` (`signin_methods.kind`, `signin_methods.hash`, `signin_methods.credential`, `signin_methods.device`, `signins.token_hash`, `signins.used_at`, `signins.ended_at`, `first_links.token_hash`, `first_links.ends_at`, `first_links.spent_at`): forced row-level security on `owner`; at most one `password` row per owner; a second person's rows unreadable in the first's transaction; then add the schema
- [X] T011 Write failing tests in `crates/sesh-gateway-core/src/relay/tests.rs` for contracts/app-api.md §1: every `/api` route but §2's refuses 403 with no cookie, an unknown or ended sign-in, an `Origin` not in `app_origins`, or no `X-Sesh-Page`; a refusal is audited once with no content; plain http off the loopback address answers `{"error":"https"}`; then rewrite `crates/sesh-gateway-core/src/relay/mod.rs` as the `/api` router with that check first, removing `USER_HEADER`, `CHAT_HEADER`, `verify_user`, `TOOL_FIELDS` and the OpenAI-shaped routes
- [X] T012 Write failing tests in `crates/sesh-gateway-core/src/chats/tests.rs` (data-model.md chat headers `name`, `main`): the core makes a chat with a 12-character id under `chats/<yyyy>/<mm>/<date>-<id>/`, writes a message to its parts in spec 122's form, lists a person's chats main-first then newest, reads one whole, renames it (header only), deletes it in one commit with origin `person`, refuses deleting a main chat, keeps at most one main chat per agent, and never reaches another person's folder; then add `crates/sesh-gateway-core/src/chats/` and remove `crates/sesh-gateway-core/src/chats.rs`
- [X] T013 Write failing tests in `crates/sesh-gateway-core/src/runs/turn/tests.rs`: a chat turn is put together from the chat's messages read through `core/chats` and the new message, with nothing from the page but the new message; the person's message is written before the turn and the reply after it, through `core/chats`; then change `core/runs/turn/` (ADR 0109's one place)
- [X] T014 Move the chat keeping out of `crates/features/past_chats/` (it keeps the index items and `read`, still told what was said through `Keeps::chats`), delete `check.rs` and its schedule, and update its tests and `crates/sesh-features/src/together/` until they pass

**Checkpoint**: a signed-in request reaches a router that knows the owner, and chats live in the folder written by the core.

## Phase 3: User Story 1 - A person signs in and chats with their agent (Priority: P1) 🎯 MVP

**Goal**: sign in with a password or a passkey; send a message; see the reply stream with its cards; sign out.

**Independent Test**: as spec.md User Story 1.

- [X] T015 [US1] Write failing tests in `crates/sesh-gateway-core/src/signin/tests.rs`: password sign-in with Argon2id (research R3), 401 alike for a wrong user name or password, the slow-down per user name and per `X-Sesh-Client` (five failures, then doubling 1 s to 60 s, reset on success), each failure audited as `signin-failed` with no password; a sign-in token is 256 bits, kept as its SHA-256, in a `__Host-sesh` cookie `HttpOnly; Secure; SameSite=Strict; Path=/`; every sign-in of a user removed from the users file ends at its next request (FR-013)
- [X] T016 [US1] Implement `crates/sesh-gateway-core/src/signin/password.rs` and `signin/mod.rs` (sign-ins: begin, touch at most once a minute, end, end others, end after 30 days since last use) and §2's password and sign-out routes, until T015 passes
- [X] T017 [US1] Write failing tests for passkey sign-in (discoverable credential, user verification required, relying party from the first https `app_origins` or `localhost`), a passkey of another person refused, a replayed assertion refused
- [X] T018 [US1] Check `cargo deny` and the image build with `webauthn-rs`; if either refuses it, use `webauthn-rp` (research R3); implement `crates/sesh-gateway-core/src/signin/passkey.rs` and §2's passkey routes until T017 passes
- [X] T019 [US1] Write failing tests for §3 `GET /api/me` and §4 `GET /api/chats`, `POST /api/chats`, `GET /api/chats/{id}`: only the owner's agents and chats; another person's agent id or chat id answers 404 exactly as an unknown one (negative isolation test for every route, SC-006)
- [X] T020 [US1] Write failing tests for §4 `POST /api/chats/{id}/messages` and §5: events `started`, `text`, `card`, `file`, `ended` in order from the stub runtime; a second message while the agent's turn runs answers 409 `busy`; the page going away mid-reply leaves the reply whole in the chat's files
- [X] T021 [US1] Implement `crates/sesh-gateway-core/src/relay/stream.rs` and the chat routes until T019 and T020 pass
- [X] T022 [P] [US1] Write failing `node --test` tests in `app/test/markdown.test.js` for `app/js/markdown.js` (research R10): paragraphs, emphasis, code, lists, links; `<script>`, `<img onerror>`, `javascript:` and `data:` addresses and unclosed marks come out as text; no image is drawn; then implement it
- [X] T023 [P] [US1] Write failing `node --test` tests in `app/test/stream.test.js` for `app/js/stream.js` reading §5's events from a byte stream split at every place; then implement it
- [X] T024 [US1] Build the sign-in screen and the chat screen (`app/index.html`, `app/js/main.js`, `app/js/api.js`, `app/js/signin.js`, `app/js/chat.js`, `app/style.css`) as the mockups (`/mnt/project-files/frontend-mockups/index.html`, the owner reviewed 2026-12-26): agent picker, messages, composer, card frames at their phone or computer size; with no sign-in every screen but sign-in and first sign-in shows the sign-in page; on a dropped stream the page reloads the chat when it reconnects
- [X] T025 [US1] Add a stack test in `crates/sesh-cli/tests/stack/household.rs` that signs in as two people over `/api`, chats with each one's stub agent, and proves neither reaches the other's agent, chat, card or file through any route (rewriting the group's Open WebUI steps)

**Checkpoint**: a person signs in and chats (MVP with US2, US3, US4, US11).

## Phase 4: User Story 2 - First sign-in from a one-time link (Priority: P1)

**Goal**: `sesh user add` prints a link that works once, for 24 hours.

**Independent Test**: as spec.md User Story 2.

- [X] T026 [US2] Write failing tests in `crates/sesh-gateway-core/src/signin/tests.rs` for `first_links` (data-model.md `first_links.ends_at`, `first_links.spent_at`): a link is made only by the operator's command; one use; 24 hours; a newer link ends older ones; a spent, expired, replaced or unknown token answers 410 alike; setting a password or making a passkey through it signs in and spends it in one transaction; two uses at once: one wins
- [X] T027 [US2] Implement `crates/sesh-gateway-core/src/signin/links.rs`, the operator command in `crates/sesh-gateway-core/src/commands.rs` and §2's `/api/first/*` routes until T026 passes
- [X] T028 [US2] Write failing CLI tests in `crates/sesh-cli/src/user.rs` for contracts/cli.md: `user add` prints the link (or says to run `user link` after `sesh up`); `user link` prints a new one; `user unlink`, `--email` and the Open WebUI column are gone; then implement them
- [X] T029 [US2] Build the first sign-in screen (`app/js/signin.js`) reading the token from the fragment, as the mockup's "Welcome" screen

## Phase 5: User Story 3 - A press on a card is the answer (Priority: P1)

**Goal**: one press, no confirm window; nothing decided outside the owner's signed-in page.

**Independent Test**: as spec.md User Story 3.

- [X] T030 [US3] Write failing tests in `crates/sesh-gateway-core/src/answers.rs` and `relay/tests.rs`: `POST /api/answers` with a pressed code answers the ask for its owner only; another person's sign-in, no sign-in, a spent code or an expired one decides nothing; a confirmation (ADR 0077) the same; the agent sees only the ask's result; the core's typed answer line in a chat no longer answers anything
- [X] T031 [US3] Change `crates/sesh-gateway-core/src/answers.rs` to take the owner from the sign-in, and add the route, until T030 passes
- [X] T032 [US3] Write failing tests in `crates/sesh-gateway-core/src/cards/tests.rs`: `frame-ancestors` names `app_origins` and nothing else; `card.js` posts `sesh:height` and `sesh:answer` only (contracts/card-messages.md); then change `cards/routes.rs` and `cards/model/card.js`
- [X] T033 [P] [US3] Write failing `node --test` tests in `app/test/frames.test.js` for `app/js/frames.js`: a message is taken only from a frame the page made, only the two types, `height` finite, `code` of at most 64 `[A-Za-z0-9_-]`; then implement it

## Phase 6: User Story 4 - The gateway keeps the chats (Priority: P1)

**Goal**: list, open, name, search and delete chats on any device.

**Independent Test**: as spec.md User Story 4.

- [X] T034 [US4] Write failing tests for §4 `PATCH` and `DELETE /api/chats/{id}` and `GET /api/chats?q=`: rename shows on a second sign-in; delete removes the directory in one commit as the person's and the index drops its items; a main chat can't be deleted; search finds names and words through the library's chat kinds, the owner's only; a new chat is named from its first message's first words (≤ 60 characters) with no model call (FR-024)
- [X] T035 [US4] Implement them until T034 passes; build the chat list (`app/js/list.js`): pinned main chats, by day, search, rename, delete, as the mockups' drawer and sidebar
- [X] T036 [US4] Confirm FR-020a: no route or control edits a sent message or asks for a new reply (a test that §4 has no such route)

## Phase 7: User Story 11 - Open WebUI is gone from the stack (Priority: P1)

**Goal**: no Open WebUI anywhere; `sesh up` and `sesh doctor` know the chat app.

**Independent Test**: as spec.md User Story 11.

- [X] T037 [US11] Write failing tests that the repository holds no Open WebUI service, setting, secret, pin, seam or test helper: extend `crates/sesh-cli/tests/principles.rs`' component map (Open WebUI out, the chat app's server in as `crates/sesh-gateway/src/app.rs`), and a guard that no source file names `open-webui`, `openwebui` or `webui` outside `docs/decisions/` and `specs/`
- [X] T038 [US11] Delete `crates/sesh-cli/src/webui.rs`, `crates/sesh-cli/src/webui/`, `crates/sesh-cli/src/doctor/webui.rs`, `crates/sesh-gateway-core/src/seams/webui.rs`, `crates/sesh-gateway-core/src/seams/webui/`, `crates/sesh-stub-llm/src/fakes/webui.rs`, `deploy/webui/`; remove `refs::Shelf` and its uses
- [X] T039 [US11] Remove the Open WebUI secrets from `crates/sesh-cli/src/secrets.rs` (`SECRETS`), `init.rs`, `secret_cmd.rs`, `backup.rs`; its rows from `crates/sesh-cli/src/minimum_versions.rs`; its rule from `.github/dependabot.yml`; the sync, chat keys and admin sign-in from `crates/sesh-cli/src/up/`; update their tests
- [X] T040 [US11] Write failing doctor tests for contracts/cli.md (`chat-app` answers with its CSP; `app-origins` warns without an https origin; `/api` refuses with no sign-in), then implement them in `crates/sesh-cli/src/doctor/`
- [X] T041 [US11] Rewrite the stack groups that drove Open WebUI (`crates/sesh-cli/tests/stack/support.rs`, `household.rs`, `strict.rs`, `lifecycle.rs`, `inference.rs`, `files_corpus.rs`) to sign in through a first link and drive `/api`; run each group
- [X] T042 [US11] Change the eval (`crates/sesh-cli/src/eval/mod.rs`) to sign its user in through a first link and drive `/api` in place of the fake Open WebUI; run `SESH_EVAL_ROUTER=own STUB_SCRIPT=pass sesh eval` and `STUB_SCRIPT=fail`

## Phase 8: User Story 5 - Background results land in the main chat (Priority: P2)

- [X] T043 [US5] Write failing tests in `crates/sesh-gateway-core/src/runs/tests.rs`: a background run's result is written into the owner's main chat with that agent through `core/chats`, marked with its run, with its cards and files; the main chat is made if missing; no key or outside call is used; then change `runs/post.rs`
- [X] T044 [US5] Write failing tests for §6 `GET /api/events`: a second sign-in of the same person gets `message` for the other's send and for a result; another person gets nothing; then implement `crates/sesh-gateway-core/src/relay/events.rs`
- [X] T045 [US5] Write failing tests in `crates/sesh-gateway-core/src/notify.rs`: an ask's and a result's link is `https://<first app origin>/#chat=<id>` with no secret; then change it
- [X] T046 [US5] Show results live in the page, with the list's mark until opened, keeping what the person is typing (`app/js/chat.js`, `app/js/list.js`)

## Phase 9: User Story 6 - Files and photos go straight to sesh (Priority: P2)

- [X] T047 [US6] Write failing tests for §7 `POST /api/files` and `GET /api/files/{id}`: one copy into `core/blobs.rs`, the owner's; over the limit 413; a refused kind 415; another person's file id 404; a photo's place never reaches the agent (ADR 0102); then implement them and change the `files` feature's `shelf` path in `crates/features/files/`
- [X] T048 [US6] Attach files in the composer and show handed-over files under a reply (`app/js/chat.js`), saying before sending when a file is too large or refused

## Phase 10: User Story 7 - Typing and thinking (Priority: P2)

- [X] T049 [US7] Write failing tests in `crates/sesh-gateway-core/src/runs/turn/tests.rs`: the model's thinking reaches §5 as `thinking` events after the link check (an unseen address becomes the outside link page's, ADR 0086) and is not written to the chat's files; a model with no thinking sends none; `POST /api/chats/{id}/stop` ends the turn with `ended: stopped` and what was written stays; then change `runs/turn/` and add the route
- [X] T050 [US7] Build the typing bubble, the thinking line (closed, counting; open to stream; "Thought for Ns" after) and the stop button in `app/js/stream.js` and `app/js/chat.js`, as the mockups' states

## Phase 11: User Story 8 - Times in the browser's zone, and the swipe (Priority: P2)

- [X] T051 [US8] Write failing tests in `crates/sesh-gateway-core/src/cards/model/` that every time a card shows is a `<time datetime>` slot written by `card.js`, and none is written by the gateway in `[gateway] time_zone` (research R12); then change the cards' words
- [X] T052 [P] [US8] Write failing `node --test` tests in `app/test/times.test.js` for `app/js/times.js`: a moment written in two zones and two clock styles; with no zone from the browser, UTC, and Account says so; then implement it and the swipe (drag left up to 64 px, spring back; trackpad `deltaX`), as the mockups

## Phase 12: User Story 9 - Phone and computer, light or dark, installable (Priority: P2)

- [X] T053 [US9] Lay out the page at 768 px and 900 px as the mockups, follow `prefers-color-scheme` with Account's override, pass it to card frames; add `manifest.webmanifest`, icons and `apple-mobile-web-app-*` tags; move `deploy/webui/custom.css` to `deploy/app/theme.css`, served at `/theme.css` by the gateway and the chat app
- [X] T054 [US9] Add the chat app's screens to `make screenshots` (sign-in, first sign-in, chat, chat list, account; phone and computer; light and dark) into `docs/screenshots/app/`, and to CI's `card-screenshots` job

## Phase 13: User Story 10 - Managing sign-in (Priority: P3)

- [X] T055 [US10] Write failing tests for §3's method routes: a fresh check older than 10 minutes asks again; the last method can't be removed; a changed password ends every other sign-in; `POST /api/signout/others` ends the rest; then implement them
- [X] T056 [US10] Build Account (`app/js/account.js`) as the mockup: passkeys, password, notifications, theme, sign-outs

## Phase 14: Polish & Cross-Cutting

- [X] T057 [P] Update `README.md` (quickstart at `http://127.0.0.1:31337`, the phone steps with `tailscale serve` for 31337 and 7002, `app_origins`), `AGENTS.md` (map, hard rules naming Open WebUI, the stack list), `docs/architecture/solutions-architecture.md`, `docs/architecture/diagram.jsx` and `docs/architecture.svg` (kept identical)
- [ ] T058 [P] Run the pinned `rust-security-review` skill (`python3 -I scripts/pinned-skills.py fetch rust-security-review`) over `crates/sesh-gateway-core/src/signin/`, `relay/` and `crates/sesh-gateway/src/app.rs`, and fix what it finds with a failing test first
- [ ] T059 Run quickstart.md on the stub stack, steps 1 to 4 and 6
- [X] T060 Run `make check` and every stack group touched; open the pull request with ADR 0117 and the constitution's amendment called out; keep going until every check is green on the latest commit, also after a merge with main

## Dependencies & Execution Order

- Phase 1 → Phase 2 (blocks everything) → US1, US2, US3, US4, US11 (the
  MVP, P1) → US5 to US10 (P2, P3) → Polish.
- T011 before every route task; T012 before T013, T034, T043; T016
  before T026 (a first link signs in); T032 before T033.
- US11's deletions (T038, T039) go after US1 to US4 work, so the stack
  tests (T041) run against the new routes, not a half-removed stack.

## Parallel Example: User Story 1

```bash
Task: "node --test for app/js/markdown.js (T022)"
Task: "node --test for app/js/stream.js (T023)"
```

## Implementation Strategy

### MVP First

Phases 1 and 2, then US1, US2, US3, US4 and US11 together: a person
signs in from a link, chats, answers a card with one press, and Open
WebUI is gone. Validate with quickstart steps 1 to 4.

### Incremental Delivery

Then US5 (results), US6 (files), US7 (typing and thinking), US8 (times
and swipe), US9 (layouts, install), US10 (account), each with its own
tests green before the next.

## Phase 15: Convergence

- [X] T061 Slow failed sign-ins by user name only, never by network address: a password's by its user name, a passkey's by its owner once its credential is known; first change `crates/sesh-gateway-core/src/signin/tests.rs` so another person's tries from the same client are not slowed per FR-010 (contradicts)
- [X] T062 Stop sending and reading the client's address: the chat app's server forwards `/api/` with no `X-Sesh-Client`, and `core/relay/account.rs` and `signin/` take no client; first change the test in `crates/sesh-gateway/src/app.rs` per plan: research R9 (contradicts)
- [X] T063 Say in ADR 0117 and SECURITY.md that failed sign-ins are slowed per user name only per FR-010 (contradicts)
