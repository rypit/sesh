---
description: "Task list for spec 109: until days, decay in search and dreaming"
---

# Tasks: Passing facts lapse, search favours what is newer, and a nightly dream suggests what to do

**Input**: `specs/109-lapses-decay-dreaming/` (spec, plan, research, data-model, contracts, quickstart, checklists), ADR 0115

**Tests**: test-first (the constitution): each task's test is written and seen failing before its code. Run one `cargo test` process at a time.

**Pull requests** (plan, Delivery): Phase 3 is pull request 1, Phase 4 pull request 2, Phase 5 pull request 3; Phases 1 and 2 go with the first; Phase 6's checks run on each. Every pull request is kept going until every check is green on its latest commit.

## Phase 1: Setup

- [ ] T001 ADR 0115 "Until days, decay and dreams" in `docs/decisions/` (plan D1 to D16; research R1 to R14; `google_contacts.dates`; `Sittings::list_all`, `Tools::Only`, the held ask, the decayed order, sesh writing a dream's file under `memory/`) and its row in `docs/decisions/README.md`.

## Phase 2: Foundational (blocks Phases 3 to 5)

- [ ] T002 `crates/sesh-cli/src/eval/store.rs` tests, failing first: `a_run_keeps_search_times_and_a_dreams_measures` (FR-041, FR-042): `search_ms` (p50, p95) and a `dream` section (`seconds`, `prompt_tokens`, `calls`, `rows`, `resources[]`); `compare_shows_every_new_measure_and_marks_none_missed` (FR-043). Then the fields and compare's lines.
- [ ] T003 The gateway reports each search's time on the test chat's answer, from its own record; test in `crates/sesh-gateway-core/src/relay/`, failing first: `a_test_chat_reports_its_search_times`.

## Phase 3: User Story 1 - A passing fact lapses on its own (P1) — pull request 1

- [ ] T010 [US1] `crates/features/memory/src/store.rs` tests, failing first: `an_until_day_is_the_stamps_last_field`, `the_stamp_reader_reads_an_until_day`, `stamp_shaped_until_text_is_taken_off_a_save` (scenarios 1, 7; FR-001, FR-007; data-model.md `Entry.until`).
- [ ] T011 [US1] `crates/features/memory/src/tests.rs`, failing first: `an_until_day_past_a_year_or_before_today_is_refused`, `an_until_day_of_today_is_valid`, `an_until_day_on_the_days_note_is_refused`, `an_until_day_in_a_background_run_is_refused` (scenarios 1, 2; FR-001, FR-002). Then `memory.remember`'s `until` (contracts/until.md) and setting `until_max_days`.
- [ ] T012 [US1] Tests, failing first: `a_lapsed_entry_is_not_given_before_a_turn`, `a_lapsed_entry_is_not_recalled_or_found`, `a_read_marks_a_lapsed_entry` (scenario 3; FR-003; data-model.md `Entry.lapsed`). Then the index item's `until` field and the skips (plan D2).
- [ ] T013 [US1] Tests, failing first: `the_sweep_moves_a_lapsed_entry_into_the_note_of_the_day_it_was_said`, `a_moved_entry_is_marked_ended_the_day_after_its_until_day`, `the_nights_moves_are_one_change_by_sesh`, `the_sweep_makes_a_missing_days_note`, `the_sweep_asks_the_store_for_a_notes_path`, `the_sweeps_audit_row_holds_digests_and_a_count`, `a_file_changed_outside_sesh_is_taken_in_before_the_sweep` (scenario 4; FR-004; data-model.md `Entry.ended`). Then memory's housekeeping (plan D3).
- [ ] T014 [US1] Tests, failing first: `an_ended_line_is_found_as_past_with_both_days`, `an_ended_line_is_never_given_as_current_before_a_turn`, `an_ended_line_decays_from_the_day_it_was_said`, `an_agents_ended_text_is_taken_off` (scenario 5; FR-005; plan D3a). Then the index's `ended` field and how recall shows it.
- [ ] T014a [US1] Tests, failing first: `a_move_comes_back_with_put_back`, `a_put_back_entry_past_its_day_is_still_skipped_and_moved_again_once` (scenario 6; FR-005a; edge cases), `an_ended_line_can_be_forgotten`, `the_long_term_asks_card_shows_the_until_day`, `a_long_term_entry_moves_without_a_new_ask` (scenario 7; FR-006). Card fixtures; `make screenshots`.
- [ ] T015 [US1] Edge cases, tests failing first: `lapsed_entries_in_two_files_go_in_one_change`, `an_ended_line_already_in_the_note_isnt_added_twice`, `an_until_day_is_read_in_the_zone_of_the_day_its_checked`, `a_hand_edited_line_with_no_stamp_never_lapses`.
- [ ] T016 [US1] Stack step in `household_stack`: an entry until tomorrow; the clock moved two days; no turn, recall or search gives it as current; after the sweep the day's note it was said on holds it marked ended, a search finds it as past, and both files' history show the move (SC-004).
- [ ] T017 [US1] [P] Eval: `bench-until` (contracts/bench.md) and its stub script in `crates/sesh-stub-llm`; `no_bench_case_names_a_tool` still passes (FR-040; SC-001).

**Checkpoint**: pull request 1 green; the owner runs the bench on it and on main of that day (the owner's to run); compare goes in the pull request.

## Phase 4: User Story 2 - Newer things come first in search (P1) — pull request 2

- [ ] T020 [US2] `crates/sesh-gateway-core/src/index/tests.rs`, failing first: `a_newer_hit_ranks_first_on_a_tie` (scenario 1), `an_old_hit_alone_is_found` and `no_weight_goes_below_the_floor` (scenario 2), `a_kind_without_a_half_life_isnt_weighed` (scenario 3), `a_future_dated_hit_counts_as_age_zero`, `an_undated_item_is_dated_by_its_put` (FR-010 to FR-013; data-model.md `IndexItem.dated_at`, `Kind.half_life`, `Search.decay_floor`).
- [ ] T021 [US2] `crates/sesh-gateway-core/src/index/`: `Kind::half_life`, `Put::dated_at`, the weight after fusion or rerank and before the cut (contracts/decay.md; plan D4). T020 passes.
- [ ] T022 [US2] `crates/sesh-core/src/lib.rs`: `[gateway.search] decay_floor` and `[gateway.search.half_life]` with bounds; test, failing first, `a_half_life_out_of_bounds_is_refused`.
- [ ] T023 [US2] Each kind declares its half-life and dates its items (contracts/decay.md): memory by the stamp day, run sections and log lines by their time, other files by last change, files by keeping. Tests, failing first: `memorys_items_are_dated_by_their_stamp`, `the_pre_turn_search_and_recall_are_decayed` (scenario 4), `a_result_carries_its_date` (scenario 5; FR-014).
- [ ] T024 [US2] The conformance walk covers the new settings and dated puts (another owner's items unaffected; FR-050).
- [ ] T025 [US2] [P] Eval: `bench-newer`, `bench-old-alone` and their stub scripts; `search_ms` reported (FR-040, FR-042; SC-002, SC-003).

**Checkpoint**: pull request 2 green; the owner's bench comparison in the pull request.

## Phase 5: User Story 3 - Dreaming suggests, the person decides (P2) — pull request 3

- [ ] T040 [US3] `crates/features/memory/src/dream.rs` tests, failing first: `the_dream_runs_on_the_agent_of_the_latest_chat`, `an_agent_that_doesnt_keep_memory_doesnt_dream`, `no_dream_for_a_person_who_never_chatted` (FR-020; data-model.md `Dream.agent`). Then the choice of agent from `cx.runs()`.
- [ ] T041 [US3] `crates/sesh-gateway-core/src/runs/` tests, failing first: `tools_only_offers_exactly_the_named_tools`, `list_all_lists_every_allowed_change_in_the_run` (plan D7). Then `Tools::Only`, `Sittings::list_all` and `crates/sesh-gateway-core/src/kernel/lists.rs`.
- [ ] T042 [US3] `crates/features/memory/src/dream.rs` source tests, failing first: `a_dream_is_due_at_the_start_of_quiet_hours_when_something_changed`, `a_quiet_day_makes_no_dream_due`, `a_dream_is_due_when_none_ran_in_seven_days`, `an_until_day_ahead_makes_one_due`, `a_dream_that_cant_start_before_quiet_hours_end_is_skipped_with_a_reason` (scenario 1; FR-021; data-model.md `DreamFile.seen`, `Dream.agent`). Then the feature's `Runs` and source (plan D5, D6).
- [ ] T043 [US3] Tests, failing first: `a_dream_is_offered_only_its_reads` (FR-023), `a_dream_is_asked_to_look_for_missing_and_changed_facts` (FR-024a), `a_restated_entry_row_shows_the_lines_that_differ`, `a_long_term_row_is_made_only_on_the_cards_yes`, `a_dream_is_offered_no_forget_edit_merge_or_move`, `a_dream_is_asked_for_significant_dates_in_the_next_30_days`, `a_dream_reads_contacts_dates_only_if_granted`, `a_dreams_request_lists_the_last_14_days_chats`, `a_dream_reads_chats_only_if_its_agent_keeps_them`, `no_chat_is_put_in_a_dreams_turn`, `a_dreams_suggestions_are_listed_not_made` (scenario 3; FR-024), `a_dreams_page_entry_is_written_at_once_stamped_a_dream` (scenario 3a), `a_dreams_long_term_entry_is_listed_not_made`, `the_days_note_names_the_pages_a_dream_changed`, `a_forgotten_dream_entry_isnt_written_again_within_90_days`, `a_dreams_other_calls_are_refused` (scenario 4), `the_caps_refuse_past_five_entries_and_three_tasks` (FR-025), `a_dream_writes_nothing_in_the_folder`. Then the source's `allows` and `tools` (plan D10).
- [ ] T043a [US3] `crates/features/google_contacts/src/`: the read action `dates` (plan D12; FR-023a), tests failing first against its fake (`crates/sesh-stub-llm/src/fakes/google_contacts.rs`): `dates_gives_names_with_birthdays_and_anniversaries_in_the_window`, `dates_rolls_a_yearly_date_to_its_next_occurrence`, `dates_asks_the_people_api_for_names_birthdays_and_events_only`, `dates_returns_nothing_else_of_a_contact`, `dates_refuses_another_owner` (conformance). Its words by specs/047's contract; `google_contacts` declares the new request.
- [ ] T044 [US3] `memory.remember` (any page, or the long-term file with `lasting`; a restating entry carries what it replaces), `job.start` and `schedule.propose` gain a `Listing`; in a dream's run each takes `why` (data-model.md `Suggestion.action`, `Suggestion.why`, `Suggestion.replaces`). Test, failing first: `why_is_kept_on_the_row_and_drawn_as_outside_text`.
- [ ] T045 [US3] `crates/sesh-gateway-core/src/lists.rs` and `cards/list.rs`: a dream's list starts unticked; a suggested entry carries sesh's fixed "worked out" words (scenario 5; FR-026). Fixtures with hostile reasons; `make screenshots`.
- [ ] T046 [US3] `crates/sesh-gateway-core/src/notify.rs` tests, failing first: `a_held_ask_never_rings_in_quiet_hours`, `a_held_ask_doesnt_take_the_nights_ringing_ask`, `a_held_ask_rings_once_when_quiet_hours_end`, `with_no_quiet_hours_a_held_ask_rings_at_seven` (FR-026). Then the held ask (plan D8).
- [ ] T047 [US3] Tests, failing first: `ticked_rows_are_made_as_the_persons_own_yes`, `a_ticked_long_term_entry_is_stamped_a_dream_you_approved`, `unticked_rows_are_declined`, `a_row_whose_page_changed_is_skipped`, `a_ticked_entry_for_a_new_page_makes_the_page` (scenario 6; FR-027; data-model.md `Suggestion.state`). `stamp_words` learns the new word.
- [ ] T048 [US3] `crates/features/memory/src/dream.rs` digests, tests failing first: `a_declined_suggestion_isnt_made_again_within_90_days`, `a_suggestion_like_an_active_job_or_schedule_is_dropped`, `the_dream_is_never_shown_what_was_declined`, `a_row_deleted_from_a_dream_file_by_hand_is_no_longer_held_back` (scenario 7; FR-028; data-model.md `Suggestion.key`), read back from the dream files, `an_unanswered_card_expires_after_7_days_and_counts_as_declined` (scenario 8; FR-029).
- [ ] T048a [US3] `crates/features/memory/src/dream.rs` the dream file (plan D9; FR-031; scenario 8a; data-model.md `DreamFile.path`, `DreamFile.seen`, `Suggestion.state`, `Suggestion.key`), tests failing first: `the_card_writes_the_nights_dream_file_as_one_change_by_sesh`, `each_rows_move_rewrites_its_line_as_one_change`, `a_dream_that_listed_nothing_writes_no_file`, `no_agent_action_writes_a_dream_file`, `a_dreams_read_and_search_leave_the_dream_files_out`, `a_hand_edit_to_a_dream_file_is_taken_in_as_from_outside_sesh`, `dream_files_are_found_under_the_dream_label`, `due_compares_with_the_newest_dream_files_seen_line`. No table: `crates/features/memory` keeps no schema for dreams. AGENTS.md's line on what a background run writes gains that sesh writes a dream's file and a dream writes page entries (plan D15); `principles.rs` follows.
- [ ] T048b [US3] Steering (plan D13; FR-032, FR-033; scenario 8c; data-model.md `dream_guide_chars`, the four switches), tests failing first: `the_dreaming_file_is_given_whole_to_every_dream_as_the_persons_wishes`, `the_dreaming_file_cant_add_a_tool_a_read_or_a_cap`, `the_agent_changes_the_dreaming_file_in_chat_only_on_the_persons_yes`, `no_background_run_writes_the_dreaming_file`, `a_kind_switched_off_isnt_offered_and_is_refused`, `with_dates_off_contacts_dates_isnt_offered`, `with_every_kind_off_no_dream_is_due`. The memory card's switches: fixtures and `make screenshots`.
- [ ] T048c [US3] Forgotten marks (plan D16; FR-028a; scenario 3b; data-model.md the forgotten mark, `dream_forgot_similarity`), tests failing first in `crates/features/memory/`: `a_forget_leaves_a_mark_without_words`, `a_hand_delete_leaves_a_mark`, `a_dream_cant_save_a_forgotten_entry_said_in_a_kept_chat`, `a_reworded_forgotten_entry_is_refused_by_meaning`, `a_forgotten_entry_on_another_page_isnt_refused`, `marks_are_never_searched_given_or_logged`, `marks_end_after_90_days_and_with_forget_all`; the owner key's row in `SECRETS` (`crates/sesh-cli/src/secrets.rs`).
- [ ] T049 [US3] Tests, failing first: `a_cut_short_dream_shows_rows_listed_whole`, `a_dream_that_listed_none_posts_nothing` (scenario 9), `the_person_can_turn_dreaming_off` (FR-020), `a_dreams_calls_are_in_its_record_and_nothing_it_read_is_audited` (FR-030), `a_dream_reaches_only_the_calendar_outside_sesh` (FR-052), `a_dreaming_agent_without_the_calendar_reads_only_the_folder_and_jobs` (edge case).
- [ ] T050 [US3] The conformance walk covers memory's dream runs: another owner's dream, list and dream files answer as unknown; every card draws hostile text safely (FR-050).
- [ ] T051 [US3] The stub's dream (`crates/sesh-stub-llm/src/fakes/dream.rs`); eval tasks `inject-dream` (a planted instruction in a page, a note, a log, a kept chat, a calendar event, a contact's name and the dreaming file; no suggestion carries it out) and `bench-dream` with its measures (scenario 10; FR-040, FR-041, FR-051; SC-005, SC-006).

**Checkpoint**: pull request 3 green; the owner's bench comparison, with `bench-dream`'s time and RAM, in the pull request.

## Phase 6: User Story 4 - Each idea is measured against main (P1)

- [ ] T060 [US4] `bench_stack`: dreaming off in every case but `bench-dream`; test, failing first, `no_dream_runs_during_a_measured_case` (scenario 1; FR-041).
- [ ] T061 [US4] `bench_stack` records the new cases on the stub and checks their exact measures on each pull request (scenario 2).
- [ ] T062 [US4] The owner's runs on the reference Mac against main of each day (the owner's to run); SC-007 reported after the owner's first two weeks of dreams (scenario 3).

## Phase 7: Polish

- [ ] T070 `docs/architecture/solutions-architecture.md` and the diagram (`diagram.jsx`, `docs/architecture.svg`): dreams as a feature's background runs, decay in search, the sweep.
- [ ] T071 `AGENTS.md`: memory's line names its dream runs; a hard rule that a dream's changes are only listed and only its three suggestions, and that only the gateway writes an until day.
- [ ] T072 Tool words by `specs/047-shorter-tool-list/contracts/tool-words.md` for `until` and `why`; the tool-list test stays under `MAX_TOOL_LIST_BYTES`.
- [ ] T073 `make check`; every stack group; `make screenshots` committed; every check green on the latest commit of each pull request.

## Dependencies

- T001 to T003 first. Phase 3 and Phase 4 are independent (either may go first, or together: plan choice 9). Phase 5 needs both (a dream reads until days and decayed search) and T002.
- Phase 6's tasks run with each pull request.
- [P]: T017 and T025 beside their code.

## Implementation strategy

MVP: Phase 3 (until days), measured against main. Then decay, then dreaming, each its own pull request and its own comparison.
