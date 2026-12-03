# Tasks: Credential cards in the chat

- [x] T001 Spec, mock-ups shown and approved, ADR 0039.
- [x] T002 [US1] Tests first: a login typed in the card is stored once and echoed nowhere; a card without its secret says one thing; nothing is saved when the audit row can't be written (`pages/credential_card.rs`, `approve::fill`).
- [x] T003 [US1, US4] A missing login in the owner's chat turn notes one card a site, at most three a reply, and none outside a turn (`browser::missing_login`, `relay/turns.rs`, `relay.rs`).
- [x] T004 [US1] A site that didn't take the stored login gets the card worded "Replace" (`browser::login`, `browser.refused_forms`).
- [x] T005 [US1] A long task's card shows the form itself and can cancel the task (`/task-login/`, the `login_card` action); the task's message no longer says "below".
- [x] T006 [US2, US3] The Google card: connect, started, connected, and not set up (`/google-card/`, `google::consent`, `google::set_up`, `connectors/google.rs` `need`).
- [x] T007 [US4] The cards are framed pages and their state routes are not (`pages::framed_page`).
- [x] T008 The stub's `[agent:login]` step; `task_stack` covers the chat-turn card and the task's card.
- [x] T009 AGENTS.md, the architecture document, ADR 0039.
- [x] T010 [FR-016] Tests first: the script's reply waits for a turn's cards and says how each ended, once; a reply the client gave up on doesn't wait (`relay/turns.rs` `wait_cards`, `settle_card`; `mcp.rs` `reply`). The relay sends a new card at once.
- [x] T011 [FR-015] "Not now" and "Keep the current one" on the login cards and "Not now" on the Google card: nothing stored, the card over, audited first, the waiting agent told.
- [ ] T012 Forgetting a stored login or disconnecting Google from the chat: waits for a choice between the mock-ups shown on 2026-12-03.
