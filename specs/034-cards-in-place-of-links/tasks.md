---
description: "Task list for feature 034: cards in place of links"
---

# Tasks: Cards in place of links

**Input**: `specs/034-cards-in-place-of-links/` (spec, plan), issue #95

**Tests**: required (constitution X); each is written before the code it checks.

- [x] T001 Spec, plan, tasks, ADR 0040.

## Part A: one stylesheet for every card (US4)

- [x] T002 Test first, in `pages/mod.rs`: `every_frame_in_the_chat_is_a_card`: every path `framed_page` accepts, listed in the test (which fails if `framed_page` gains a prefix the list lacks), serves a page with the frame rule and the shared base and no `<a ` element. `/frame/` is a temporary, commented exception until T012.
- [x] T003 `pages/card.rs`: the frame rule (moved from `approvals::render::CARD_FRAME`, one definition), the base style and buttons, `shell`, `page` and `BASE_JS` (moved from `credential_card.rs`); the credential, Google and logins cards on it, with no visual change.
- [x] T004 The memory card on the shared base: its buttons take the shared classes (at least 36 pixels tall, specs/031 SC-005), and Forget's second tap is `.danger` then `.sure-go`, in place. The memories page is unchanged.
- [x] T005 The approval card on the shared base: the page-only button rules move from `render::CSS` to the full page's own style; the card's buttons are the shared ones (`alt` on the secondary ones). The full page is unchanged.
- [x] T006 The live view on the shared base, "Open" the plain main button (`the_view_is_a_card_like_the_others` adjusted); its window's buttons are the shared ones.

## Part C: the memory note card (US3)

- [x] T007 Tests first, then `pages/my_memories.rs`: the note is a card on `card::page`: "Memory", one line with the count and the agent's display name (bounded, cleaned, escaped, as before), and a `.sm.alt` button "See what I remember" that puts the memory card in its place; no link.

## Part B: the schedules and tasks card (US1)

- [x] T008 Tests first, in `pages/mod.rs`: a person sees and changes only their own schedules and tasks from the card; a wrong, expired or other page's grant gets the one answer; a focus id that isn't theirs is ignored; every action is audited as on the page; agent-written text is escaped; `/frame/{grant}` serves the card.
- [x] T009 Factor `pages/my_schedules.rs` so the page and the card share its words and rules (`schedule_html`, `task_html`, `step_html`, `activity_html`, the settings form).
- [x] T010 `pages/schedules_card.rs`: `GET /schedules-card/{grant}` (framed, in `framed_page` and its test), `POST /schedules-card/{grant}/state`; the actions through the page's handlers for `/schedules/{grant}/act` and `/settings`, at the card's own address (`/schedules-card/{grant}/act`, `/settings`) behind `framed_calls`; Cancel and "Delete this record" take a second tap; "Add the login" swaps the frame for the login card; height told after every render and on every `details` toggle; usable at 358 pixels.
- [x] T011 Where the card is added: `schedule::run::page_frame` replaced by the card's address with a focus (`?s=` from a run's note and post, `?t=` from `task::post_pending`, none after a "task started" line in `relay.rs`); a task waiting for a login keeps `/task-login/…`. `relay.rs`, `schedule/tests.rs` and `task/tests.rs` expect `/schedules-card/`.
- [x] T012 `/frame/{grant}` serves the card; remove `/frame/`'s exception from `every_frame_in_the_chat_is_a_card`.

## Part D: `schedule.show()` (US2)

- [x] T013 Tests first, then `connectors/schedule.rs`: `show`, a read (`Effect::Read`), no arguments, returns `{"shown": true}`; only in the owner's chat turn, with `browser.logins`'s words otherwise; adds the card once a turn (`gw.turns.show_card`, `has_card`). No policy row and no `CONFIRMS` entry.
- [x] T014 The stub's `[agent:show-schedules]` step and its unit test.

## Docs and checks

- [x] T015 `AGENTS.md` and the architecture document for parts A and C: `card.rs` as the one place for a card's look, `every_frame_in_the_chat_is_a_card`, the note as a card.
- [x] T016 `AGENTS.md`, the architecture document and the README for parts B and D: the schedules paragraph (the page or its card), `schedule.show()` and `[agent:show-schedules]`.
- [x] T017 `make check`; `schedule_stack`, `task_stack`, `memory_stack`, `browser_stack` and `agent_stack`, one at a time.
- [x] T018 Screenshots inside Open WebUI on a stub stack (`STUB_SCRIPT=agent`), light and dark, one at 358 pixels wide: the schedules card under a scheduled result, a task's result and after `[agent:show-schedules]`; the note and the memory card it opens; the approval card, the login card, "Your logins" and the live view.

## Follow-ups

- [x] T019 Tests first, then FR-015: an approval names the agent as its person knows it. `approvals::display_name` (the one reader of `Agent::shown()` for approvals, in `SHOWN_READERS` in place of `pages/approve.rs`) and `approvals::asker` ("max (house)"); the page and the card's heading and standing "only …" (`pages/approve.rs`), the notification (`Ask::shown`, `calls.rs`), `schedule.propose`'s "Run by" and main-chat choice (`connectors/schedule.rs`) and a long task's notification (`notify::task`). Tests: `the_page_the_card_and_the_push_name_the_agent_by_its_display_name`, `the_notification_names_the_agent_as_its_person_knows_it`, `the_display_name_is_read_from_the_agents_file`, and the schedule and task tests' expectations; `secrets_stack`'s notification text. specs/024's contract lists the places.

- [x] T020 Tests first (`a_task_that_did_not_finish_never_says_finished` in `pages/mod.rs`, `a_result_says_finished_only_for_a_task_that_finished` in `task/tests.rs`: every state against nothing changed, a change waiting and a change made, on the page, the card and the result in the chat), then `task::status_line`: a task that failed, was cancelled or stopped says "Nothing was changed" or what it changed, never "Finished, nothing was changed"; one still going says "Nothing has been changed yet"; a stopped result says "Nothing was changed." also above what wasn't made. A finished task's lines are unchanged.

- [x] T021 FR-016, SC-005: every card of a reply stays on it. Checked first: the pinned Open WebUI lays stored embeds one under another (`flex-wrap`, `w-full`), but its page shows only the latest `embeds` event's list during a reply; a one-frame stack of nested frames was built and refused by Chrome (a card's `frame-ancestors` can't name the stack's sandboxed, opaque origin), so it was dropped (spec FR-016). Tests first (`every_card_of_a_reply_stays_on_it_in_order`, `a_reply_with_several_cards_carries_them_all_in_one_list` in `relay.rs`), then `relay::Frames` and `embeds_event`: each `embeds` event carries every card so far, in order, with `replace` from the second; the first card alone as before. `AGENTS.md` and the architecture document.
- [x] T022 FR-017, SC-006: a schedule's or task's card moves to the newest post about it. Tests first (`a_schedules_card_moves_to_the_next_post_about_the_same_schedule` and `a_card_stays_above_when_the_person_writes_meanwhile` in `webui_chats.rs`, `consecutive_posts_about_a_schedule_carry_its_card_once` in `schedule/tests.rs`, `a_tasks_result_takes_its_card_from_right_above_and_no_other` in `task/tests.rs`, and `schedule_stack`: no two messages in a row carry the schedule's card), then `Post::moves` and `webui_chats::take_card` (the parent patched as the post is linked; put back when the post ends up under the person's message), `Focus::mark`, and the marks on `schedule::run::note`, a run's result and `task::post_pending`. The card is taken by sending the message with what is left of `embeds`, empty if nothing: Open WebUI merges a message's fields, so one sent without `embeds` keeps them (found on `schedule_stack`; the fake Open WebUI now merges fields too). No schema change. `AGENTS.md` and the architecture document.
- [x] T023 Tests first (`every_frame_in_the_chat_is_a_card`, `the_view_is_a_card_like_the_others`), then the memory card and the live view say what they are above their title (`.who` "Memory", "Browser"), as every other card does; the live view's state line is `.note`.
- [x] T024 Tests first (`no_card_reaches_a_runtime` in `relay.rs`), then FR-018: `relay::filter_request` removes every message's `embeds`.
- [x] T025 (Superseded by T029: the lines it wrote were dropped.) Tests first (`every_kind_of_card_has_one_row`, `no_line_holds_an_agents_words_says_below_or_links_but_googles` and `a_reply_says_each_cards_line_once_in_the_cards_order` in `relay/lines.rs` and `relay.rs`; `a_reply_that_started_a_task_says_so_in_the_gateways_words` now finds no word of the title), then FR-019: `relay::lines` (`Card`, `LINES`, `line`), `Frames::add` taking the card's kind and `Frames::lines`, written before the reply's end; `connect_line` and `started_line` folded into the table.
- [x] T026 Tests first (the show methods' results in `connectors/memory.rs`, `schedule/tests.rs` and `pages/credential_card.rs`; `task.start`'s note; the `waiting` and `next` texts in `mcp.rs`), then FR-020: `relay::lines::SHOWN`, the notes and descriptions.
- [x] T027 (Widened by T031 to every step.) Tests first (the stub's unit tests), then FR-021: the stub's replies for `task`, `task-gated-start`, `task-login-start` and `login`; `task_stack`'s expectations of the reply's text.
- [x] T028 `AGENTS.md` and the architecture document: the lines and what an agent is told; `make check`; `schedule_stack`, `task_stack`, `memory_stack`, `browser_stack`, `secrets_stack` and `google_docs_stack`, one at a time (`agent_stack` in CI).
- [x] T029 Tests first (`only_googles_card_has_a_line` and `the_agent_is_told_the_card_speaks_for_itself` in `relay/lines.rs`; `a_reply_gets_no_text_with_a_card_but_googles_link_once` and `a_reply_that_started_a_task_carries_the_card_and_no_text` in `relay.rs`), then FR-019 as decided after the screenshots: every row of `relay::lines::LINES` is none but Google's; `Card::Started`, `Frames::say` and the "task started" line, streamed or not, are gone.
- [x] T030 Tests first (the `waiting` and `next` texts in `mcp.rs`, `task.start`'s note in `task/tests.rs`), then FR-020 said plainly: the card on your reply tells your owner; a short reply is enough; never "in its own words".
- [x] T031 Tests first (`no_step_ever_pastes_a_tool_result`, `a_reply_says_what_a_result_found_in_plain_words`, the forecast step's test), then FR-021: the stub's `sentence` for every step; `agent_stack`'s terminal check reads the stub's fixed sentence, said only for the runtime's "unavailable tool" result.
- [x] T032 `AGENTS.md`, the architecture document and specs/023 FR-001a; `make check`; `memory_stack`, `schedule_stack`, `task_stack`, `browser_stack`, `secrets_stack`, `google_docs_stack` and `files_stack`, one at a time (`agent_stack` and `agent_lifecycle_stack` in CI).

## Dependencies

T001 → part A (T002 → T003 → T004, T005, T006) → part C (T007) → part B (T008 → T009 → T010 → T011 → T012) → part D (T013 → T014) → T015, T016 → T017 → T018.
