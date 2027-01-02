# Ledger: the checks written so far

Part of the ledger of guarantees (specs/037, ADR 0043 decision 22). Each
row names a ledger line and a test in the new suite that checks it. A
line with a part that belongs to a later phase says which part is
checked; the rest waits for the phase named.

`kernel/tests.rs` is `crates/sesh-gateway/src/core/kernel/tests.rs`;
`conformance.rs` is `crates/sesh-gateway/src/core/testing/conformance.rs`;
`runs/tests.rs` is `crates/sesh-gateway/src/core/runs/tests.rs`;
`deferred.rs` is `crates/sesh-gateway/src/core/deferred.rs`;
`cards/tests.rs` is `crates/sesh-gateway/src/core/cards/tests.rs`;
`model/` is `crates/sesh-gateway/src/core/cards/model/` (the card
model: `mod.rs`, `render.rs`, `words.rs`, `icon.rs`);
`index/` is `crates/sesh-gateway/src/core/index/` (`tests.rs`,
`query.rs`, `passages.rs`);
`handles.rs` is `crates/sesh-gateway/src/core/testing/handles.rs`;
`commands.rs` is `crates/sesh-gateway/src/core/commands.rs`;
`seams/` is `crates/sesh-gateway/src/core/seams/`;
`outside.rs`, `credentials.rs` and `shown.rs` are in `crates/sesh-gateway/src/core/`;
so are `agents/` (`tests.rs`, `caps.rs`, `auth.rs`), `relay/`
(`tests.rs`, `reply.rs`), `ports/tests.rs`, `notify.rs` and `hooks.rs`.
`memory/tests.rs` is `crates/sesh-gateway/src/features/memory/tests.rs`,
the first feature's tier (T017); `web/tests.rs`, `wiki/tests.rs`,
`weather/tests.rs` and `places/tests.rs` are beside it (T026), and so
are `news/tests.rs` (T021) and `docs/tests.rs` (T022). `text.rs` is
`crates/sesh-gateway/src/core/text.rs`.

| Ledger id | Test |
| --- | --- |
| L-ISO-002 | `kernel/tests.rs::an_agent_whose_owner_is_gone_gets_no_scope` |
| L-ISO-003 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read`; `conformance.rs::tests::the_test_feature_conforms`; `input.rs::tests::an_actions_schema_is_derived_from_its_type_in_the_subset` (an action's arguments are its type: nothing undeclared reaches it) |
| L-ISO-004 | `kernel/tests.rs::a_handler_sees_only_its_owners_rows`; `crates/sesh-gateway/src/core/data.rs::tests::a_statement_without_an_owner_clause_sees_only_its_owner` |
| L-ISO-006 | `conformance.rs::tests::the_test_feature_conforms`; `kernel/tests.rs::a_handlers_refusal_rolls_back_what_it_wrote`; `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated`; `conformance.rs::tests::an_id_from_another_owner_is_tried_and_an_unseeded_id_fails_the_walk` (each owner's seeded ids tried as the other's, on every surface) |
| L-ISO-007 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-ISO-008 | `kernel/tests.rs::a_run_grants_nothing` |
| L-ISO-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `agents/tests.rs::a_call_needs_its_executions_capability_from_its_agents_executor` |
| L-ISO-010 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `agents/tests.rs::only_granted_tools_offered_in_this_kind_of_run_are_listed` |
| L-ISO-071 | `kernel/tests.rs::the_operators_rule_commands_check_every_value` |
| L-APR-001 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-APR-002 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-APR-004 | `kernel/tests.rs::a_person_or_the_operator_acts_without_a_gate_and_is_always_audited` |
| L-APR-006 | `kernel/tests.rs::a_changed_call_or_another_agent_needs_its_own_approval` |
| L-APR-021 | `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` |
| L-APR-022 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-023 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-024 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes`; `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` (what the card says afterwards) |
| L-APR-025 | `kernel/tests.rs::before_a_stored_call_runs_it_is_checked_again` |
| L-APR-026 | `kernel/tests.rs::an_ask_runs_only_under_the_owner_it_was_made_for` |
| L-APR-027 | `kernel/tests.rs::a_call_cut_off_by_a_restart_is_never_run_again` |
| L-APR-028 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call` (the legacy `approved` state is gone: open question 13) |
| L-APR-029 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-030 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-032 | `kernel/tests.rs::the_hold_returns_an_answer_given_while_it_waits`; `agents/tests.rs::a_cancelled_request_stops_waiting_at_once` |
| L-APR-033 | `kernel/tests.rs::an_unanswered_ask_is_no_error_and_a_channel_down_refuses`; `agents/tests.rs::execute_runs_in_the_run_in_progress_and_says_what_the_core_did` |
| L-APR-034 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel`; `runs/tests.rs::no_notification_names_anything_of_the_call`; `notify.rs::tests::every_word_is_the_cores_and_the_link_is_the_ask_cards_with_its_secret_in_the_fragment`; `seams/ntfy.rs::tests::a_message_goes_to_its_topic_with_one_view_action_or_none` |
| L-APR-037 | `kernel/tests.rs::an_agent_may_hold_only_so_many_asks` |
| L-APR-042 | `kernel/tests.rs::a_run_grants_nothing`; `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` |
| L-APR-043 | `kernel/tests.rs::standing_rules_decide_only_calls_that_would_ask` |
| L-APR-044 | `kernel/tests.rs::when_the_rules_cant_be_read_the_call_asks` |
| L-APR-045 | `kernel/tests.rs::a_rule_covers_a_call_only_when_every_value_matches`; `crates/sesh-gateway/src/core/policy.rs::tests::hosts_match_exactly_or_with_their_subdomains` (no address kind: d29) |
| L-APR-046 | `kernel/tests.rs::always_allow_saves_its_rule_first_within_the_offer`; `crates/sesh-gateway/src/core/policy.rs::tests::an_answer_widens_only_as_offered_and_must_cover_the_call` |
| L-APR-047 | `kernel/tests.rs::only_a_person_or_the_operator_makes_a_rule` |
| L-APR-048 | `kernel/tests.rs::always_allow_saves_its_rule_first_within_the_offer` |
| L-APR-049 | `kernel/tests.rs::the_operators_rule_commands_check_every_value` |
| L-APR-050 | `kernel/tests.rs::rules_are_immutable_and_revoked_by_a_timestamp` |
| L-APR-051 | `kernel/tests.rs::a_change_without_standing_rules_never_takes_one` |
| L-SEC-043 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel`; `runs/tests.rs::no_notification_names_anything_of_the_call`; `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit`; `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `agents/tests.rs::execute_runs_in_the_run_in_progress_and_says_what_the_core_did`; `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` |
| L-AUD-002 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns`; `conformance.rs::tests::the_test_feature_conforms` |
| L-AUD-003 | `kernel/tests.rs::a_change_is_audited_before_and_after_and_a_read_once` |
| L-AUD-004 | `kernel/tests.rs::a_change_that_acted_but_could_not_record_its_outcome_says_so` |
| L-AUD-005 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns` |
| L-AUD-006 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-007 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-008 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-AUD-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; `kernel/tests.rs::standing_rules_decide_only_calls_that_would_ask`; `agents/tests.rs::a_call_needs_its_executions_capability_from_its_agents_executor`; `agents/tests.rs::the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones` (a bad agent token) |
| L-AUD-013 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones` |
| L-AUD-014 | `conformance.rs::tests::the_test_feature_conforms` (asks, standing rules and card grants: no DELETE, exactly the declared rights); `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things` (a grant is never deleted but by `card_grants_prune()`) |
| L-AUD-015 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones`; `deferred.rs::tests::the_audit_logs_retention_prunes_old_rows_and_audits_that_it_did`; `deferred.rs::tests::the_core_starts_every_job_under_the_supervisor` (the setting's bounds: cli) |
| L-AUD-037 | `kernel/tests.rs::the_audit_log_names_the_agent_by_its_id` (the gateway's half) |
| L-CNT-001 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call`; `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once`; `kernel/tests.rs::an_outcome_nobody_collects_is_erased_when_its_hold_ends` |
| L-CNT-002 | `crates/sesh-gateway/src/core/audit.rs::tests::content_is_kept_as_its_length`; `crates/sesh-gateway/src/core/audit.rs::tests::ids_choices_sites_and_numbers_stay`; `crates/sesh-gateway/src/core/audit.rs::tests::long_ids_lists_and_depth_are_cut` |
| L-CNT-003 | `crates/sesh-gateway/src/core/audit.rs::tests::a_field_nobody_listed_is_private` |
| L-CNT-005 | `crates/sesh-gateway/src/core/audit.rs::tests::a_url_is_its_host_and_a_place_is_hidden` |
| L-CNT-006 | `crates/sesh-gateway/src/core/audit.rs::tests::a_reason_is_cut_to_120_characters` |
| L-AUD-036 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-CNT-007 | `runs/tests.rs::no_notification_names_anything_of_the_call`; `conformance.rs::tests::the_test_feature_conforms` (no planted value in a notification); `notify.rs::tests::every_word_is_the_cores_and_the_link_is_the_ask_cards_with_its_secret_in_the_fragment` |
| L-CNT-016 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` (a schedule's and a goal's own rows: T024, T025) |
| L-CNT-017 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat`; `runs/tests.rs::no_notification_names_anything_of_the_call`; `notify.rs::tests::every_word_is_the_cores_and_the_link_is_the_ask_cards_with_its_secret_in_the_fragment` |
| L-CNT-021 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-CNT-022 | `runs/tests.rs::old_ended_runs_are_pruned_with_their_records_but_never_one_waiting_to_post` (the core's runs; "after its goal ends": T025) |
| L-CNT-023 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` (no error text is kept at all) |
| L-CNT-027 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit`; `relay/tests.rs::every_embeds_event_carries_all_cards_so_far_and_nothing_twice`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (the relay's `embeds` events); `memory/tests.rs::show_returns_the_cards_summary_and_shows_it_once_wherever_it_is_called` (`memory.show`) |
| L-CNT-031 | `deferred.rs::tests::deferred_work_runs_after_commit_and_names_its_thing_by_id_only` |
| L-ISO-025 | `runs/tests.rs::no_notification_names_anything_of_the_call` (only that owner answers: `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; another person's grant on the ask decides nothing: `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`) |
| L-ISO-076 | `runs/tests.rs::a_chat_that_is_gone_or_not_the_owners_gives_way_to_the_main_chat`; `seams/webui/tests.rs::a_post_goes_into_the_owners_own_chat_linked_to_its_parent_with_its_cards_beside_the_text` |
| L-UNT-012 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another`; `runs/tests.rs::a_run_is_never_started_for_an_agent_gone_or_without_the_feature`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (a chat's) |
| L-UNT-028 | `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted` |
| L-UNT-029 | `runs/tests.rs::the_status_line_comes_from_the_record_alone`; `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` |
| L-UNT-045 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit`; `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` (the agent is given no card address); `agents/tests.rs::execute_runs_in_the_run_in_progress_and_says_what_the_core_did`; `hooks.rs::tests::each_hook_is_called_at_its_moment_and_held_to_its_contract` |
| L-OTH-013 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another`; `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (a chat's) |
| L-OPS-050 | `runs/tests.rs::while_open_webui_cant_be_reached_results_wait_in_order` (the core's half; the doctor's: cli) |
| L-APR-041 | `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` (the goal's own state: T025) |
| L-CRD-024 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`; `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` (the order beside a schedule's focused card: T024); `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` |
| L-RUN-001 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another`; `seams/runtime.rs::tests::a_background_run_asks_with_the_runtimes_own_key_and_keeps_the_plain_reply`; `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` |
| L-RUN-002 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another` (a skipped time is the schedule's: T024); `relay/tests.rs::a_chat_waits_for_the_agents_background_run` (a chat's side) |
| L-RUN-004 | `runs/tests.rs::a_yes_to_an_ask_a_chats_run_waited_on_starts_one_run_in_that_chat` (the core's half: the run that asked holds the chat; the relay's note: T012) |
| L-RUN-010 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (a runtime's embeds dropped) |
| L-RUN-011 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` |
| L-RUN-015 | `runs/tests.rs::while_open_webui_cant_be_reached_results_wait_in_order`; `runs/tests.rs::a_chat_that_is_gone_or_not_the_owners_gives_way_to_the_main_chat` (a schedule keeping the main chat from then on: T024); `seams/webui/tests.rs::a_refused_key_or_none_is_key_refused_and_down_is_down` (the seam's answers the core waits on) |
| L-RUN-019 | `runs/tests.rs::no_notification_names_anything_of_the_call` |
| L-RUN-022 | `runs/tests.rs::a_run_past_its_time_is_cut_short_not_failed` |
| L-RUN-025 | `runs/tests.rs::an_agent_acts_only_in_a_run_of_its_own_in_progress` (the core's half; a goal's states: T025); `agents/tests.rs::without_a_run_in_progress_nothing_runs` |
| L-RUN-026 | `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted` (the core's half; posting at the goal's end: T025) |
| L-RUN-027 | `runs/tests.rs::a_change_an_earlier_run_of_the_goal_made_is_not_made_again` |
| L-RUN-030 | `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` (an approval; a site login: T023) |
| L-RUN-031 | `runs/tests.rs::runs_cut_off_by_a_restart_fail_once_and_never_run_again`; `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` |
| L-RUN-032 | `runs/tests.rs::a_yes_to_an_ask_a_chats_run_waited_on_starts_one_run_in_that_chat`; `runs/tests.rs::a_declined_or_expired_ask_starts_nothing_and_its_notice_waits`; `runs/tests.rs::an_ask_answered_while_its_run_goes_on_starts_no_other`; `runs/tests.rs::a_schedules_follow_up_finishes_its_work_unless_a_later_run_has_started` (a login provided: T023); `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (end to end, through the ports) |
| L-RUN-033 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`; `memory/tests.rs::show_returns_the_cards_summary_and_shows_it_once_wherever_it_is_called` (`memory.show` in a schedule's run) |
| L-RUN-034 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` |
| L-RUN-035 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`; `runs/tests.rs::an_asks_outcome_and_a_session_given_back_are_each_a_notice_once`; `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (a credential card's outcome is a notice; its run started by a provided login: T023) |
| L-RUN-038 | `runs/tests.rs::the_status_line_comes_from_the_record_alone`; `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` (a goal's card: T025) |
| L-RUN-039 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-RUN-040 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-RUN-041 | `runs/tests.rs::old_ended_runs_are_pruned_with_their_records_but_never_one_waiting_to_post` (goals: T025) |
| L-RUN-043 | `runs/tests.rs::a_run_is_never_started_for_an_agent_gone_or_without_the_feature` |
| L-CRD-001 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` |
| L-CRD-002 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` (the card routes; every other port's routes: the ports, T008/T012); `cards/tests.rs::the_operators_link_opens_the_same_card_as_a_page_bound_to_that_owner_and_card` (a full page refuses every frame) |
| L-CRD-003 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` (the gateway's half: bare origins only, none set frames nothing; the setting's validation: cli) |
| L-CRD-005 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page`; `cards/tests.rs::a_card_about_one_thing_is_bound_to_it`; `conformance.rs::tests::the_test_feature_conforms` (every delivered card has an address) |
| L-CRD-006 | `model/mod.rs::tests::the_shell_carries_one_script_the_nonced_card_script`; `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` (one shell for every declared card; the live view: T023) |
| L-CRD-007 | `model/mod.rs::tests::the_shell_carries_one_script_the_nonced_card_script`; `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` |
| L-CRD-008 | `conformance.rs::tests::the_test_feature_conforms`; `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk`; `cards/tests.rs::every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network` (every shot of the gallery with hostile text: each ask's samples in every outside place, the live view's stills with their status line) |
| L-CRD-009 | `model/render.rs::tests::the_check_finds_what_it_must`; `model/render.rs::tests::a_card_shows_its_icon_before_its_label_and_nothing_else` |
| L-CRD-010 | `model/words.rs::tests::words_cant_be_made_from_a_string`; `conformance.rs::tests::the_test_feature_conforms` (cards' words printed for review) |
| L-CRD-011 | `model/words.rs::tests::outside_is_escaped_and_isolated`; `model/mod.rs::tests::hostile_text_carries_every_kind_of_trouble_and_draws_safely`; `conformance.rs::tests::the_test_feature_conforms` |
| L-CRD-013 | `model/render.rs::tests::a_card_shows_its_icon_before_its_label_and_nothing_else`; `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` (an ask's icon is its feature's first card's, by the declaration) |
| L-CRD-014 | `model/icon.rs::tests::every_icon_is_in_the_font_the_source_describes`; `model/icon.rs::tests::the_style_draws_every_icon_from_the_shipped_font`; `model/icon.rs::tests::names_and_codepoints_are_unique`; `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` (served compiled in) |
| L-CRD-015 | `model/mod.rs::tests::the_card_script_reads_the_contracts_attributes_and_nothing_from_the_chat`; `model/mod.rs::tests::a_card_can_hand_the_script_on_to_the_card_it_shows` |
| L-CRD-016 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page`; `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things`; `cards/tests.rs::the_operators_link_opens_the_same_card_as_a_page_bound_to_that_owner_and_card` (a full page) |
| L-CRD-017 | `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things` |
| L-CRD-018 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` |
| L-CRD-034 | `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk`; `conformance.rs::tests::the_test_feature_conforms` (every button declared `confirm` is drawn with the two-tap confirm); `memory/tests.rs::the_declaration_is_what_it_should_be`; `conformance.rs::tests::every_registered_feature_conforms` (a `confirm` button drawn with the two taps) |
| L-CRD-035 | `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated`; `cards/tests.rs::the_operators_link_opens_the_same_card_as_a_page_bound_to_that_owner_and_card` |
| L-CRD-037 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (the card asks by host with no value; one a host a run, no cap of three, as the owner confirmed for now: open question 3) |
| L-CRD-038 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (every word the core's but the validated host; a goal's title: T025) |
| L-CRD-039 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (whether it replaces is the store's answer) |
| L-CRD-041 | `cards/tests.rs::declining_a_login_card_is_audited_first_and_stores_nothing`; `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` |
| L-CRD-047 | `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk`; `conformance.rs::tests::the_test_feature_conforms`; `conformance.rs::tests::every_registered_feature_conforms` (memory's two cards: their fixtures, plain and hostile; every action that may ask has a sample of its ask, a call its input takes, with a file for each file field it fills, drawn safely plain and hostile: `samples`); `cards/tests.rs::every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network` (each ask drawn in its own words, choices and standing-rule offer); `cards/tests.rs::the_live_view_is_drawn_still_in_each_state_a_person_sees` (the live view's four stills); `schedule/tests.rs::the_cancel_asks_sample_is_what_its_card_reads_from_the_row` |
| L-CRD-049 | `model/render.rs::tests::each_block_draws_as_its_html`; `model/render.rs::tests::things_are_drawn_as_what_they_are`; `model/render.rs::tests::a_card_reads_its_times_against_its_clock_and_says_who_it_is_from`; `model/words.rs::tests::a_moment_is_said_as_a_person_says_it_in_their_own_zone`; `model/words.rs::tests::days_dates_clocks_spans_and_sizes_read_as_words`; `model/words.rs::tests::a_time_on_a_card_is_drawn_in_words_against_its_clock`; `model/render.rs::tests::actions_carry_what_the_card_script_reads`; `model/render.rs::tests::form_fields_draw_as_controls_with_the_gateways_labels`; `model/mod.rs::tests::a_shell_that_cant_know_its_icon_holds_an_empty_slot`; `model/mod.rs::tests::the_live_view_has_its_frame_before_its_first_picture` |
| L-CRD-050 | `model/mod.rs::tests::the_style_reads_open_webuis_theme_and_stays_small`; `model/mod.rs::tests::the_theme_variables_are_the_ones_the_doctor_checks` (the gateway's half; the doctor's: cli) |
| L-CRD-053 | `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` |
| L-APR-003 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` |
| L-APR-005 | `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated`; `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk` (a button names its own feature's action) |
| L-APR-009 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `cards/tests.rs::an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere` (each field as its declared kind; every argument somewhere, an internal one only under "Exactly what will be done"); `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` (a file reference drawn as its file, resolved by the core) |
| L-APR-010 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `cards/tests.rs::an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere` |
| L-APR-011 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `model/words.rs::tests::every_hidden_and_direction_character_is_shown_as_its_marker` |
| L-APR-012 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` |
| L-APR-013 | `model/mod.rs::tests::the_shell_carries_one_script_the_nonced_card_script` (an ask's card is a card: the one strict shell) |
| L-APR-014 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` (the words are the declaration's `Prompt`) |
| L-APR-020 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `notify.rs::tests::every_word_is_the_cores_and_the_link_is_the_ask_cards_with_its_secret_in_the_fragment`; `agents/tests.rs::the_status_page_says_who_waits_and_cannot_decide` |
| L-APR-038 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` (bound to its ask and owner, decided by the kernel's answer, the first wins); `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (through the people's port; the Open WebUI account: open) |
| L-UNT-047 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `model/render.rs::tests::each_block_draws_as_its_html` |
| L-UNT-048 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it`; `model/words.rs::tests::every_hidden_and_direction_character_is_shown_as_its_marker` |
| L-UNT-049 | `cards/tests.rs::an_asks_card_shows_the_question_and_the_call_and_answers_it` |
| L-UNT-050 | `model/words.rs::tests::outside_is_escaped_and_isolated` |
| L-UNT-052 | `model/words.rs::tests::words_cant_be_made_from_a_string`; `model/words.rs::tests::words_are_escaped_and_filled_only_with_what_a_slot_may_hold` |
| L-UNT-053 | `model/words.rs::tests::outside_is_bounded_to_its_maximum`; `model/words.rs::tests::outside_is_escaped_and_isolated`; `model/words.rs::tests::a_line_mixes_the_gateways_words_and_outside_text` |
| L-UNT-054 | `model/words.rs::tests::every_hidden_and_direction_character_is_shown_as_its_marker` |
| L-UNT-055 | `model/render.rs::tests::form_fields_draw_as_controls_with_the_gateways_labels`; `model/render.rs::tests::a_row_carries_its_id_and_a_card_its_polling` |
| L-UNT-056 | `model/mod.rs::tests::hostile_text_carries_every_kind_of_trouble_and_draws_safely`; `conformance.rs::tests::the_test_feature_conforms` |
| L-UNT-022 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` |
| L-UNT-042 | `handles.rs::a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed`; `web/tests.rs::a_failed_or_unreadable_or_oversized_answer_is_refused_and_says_so` (a feature's reply over 2 MiB) |
| L-ISO-054 | `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things`; `cards/tests.rs::a_card_about_one_thing_is_bound_to_it` (each card's own lifetime is its declaration's: memory's an hour); `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact` (the note's grant opens that owner's list and nothing else; the operator's link: not built, below) |
| L-ISO-055 | `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things`; `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (an agent's token on the people's port) |
| L-ISO-056 | `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated` |
| L-ISO-063 | `handles.rs::a_file_reference_is_its_agents_for_its_owner_and_expires`; `docs/tests.rs::an_upload_takes_only_the_callers_live_reference_of_an_allowed_type` (`docs.upload`: another agent's, an expired or an unknown reference reads as unknown; only a PDF or an image, within docs' `max_mb`) |
| L-ISO-065 | `handles.rs::a_file_reference_is_its_agents_for_its_owner_and_expires` (the core's half; the files feature's: T020) |
| L-ISO-067 | `index/tests.rs::the_index_never_returns_one_owners_items_to_another` |
| L-ISO-068 | `index/tests.rs::the_index_never_returns_one_owners_items_to_another`; `index/tests.rs::a_feature_puts_only_its_kinds_and_searches_what_it_declares` (the core's half; `library.search`: T019) |
| L-ISO-069 | `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-ISO-017 | `commands.rs::tests::the_operator_lists_and_runs_every_features_commands_with_the_admin_token`; `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (the admin port's routes; an agent's token on the admin and people's ports) |
| L-SEC-002 | `seams/secrets.rs::tests::infisical_creates_replaces_reads_and_deletes`; `handles.rs::a_features_credential_goes_only_to_its_own_service_and_never_back` |
| L-SEC-003 | `handles.rs::a_features_credential_goes_only_to_its_own_service_and_never_back`; `handles.rs::only_declared_hosts_and_never_the_home_network_for_the_public_internet`; `credentials.rs::tests::where_a_credential_is_kept_names_its_feature_and_hides_whose` |
| L-SEC-004 | `handles.rs::a_features_credential_goes_only_to_its_own_service_and_never_back` |
| L-SEC-005 | `conformance.rs::tests::the_test_feature_conforms` (secrets planted for every declared credential, every result scanned); `handles.rs::a_features_credential_goes_only_to_its_own_service_and_never_back` |
| L-SEC-006 | `conformance.rs::tests::the_test_feature_conforms` (the audit log scanned for planted secrets) |
| L-SEC-014 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (no handle stores a credential: `credentials.rs` has no store) |
| L-SEC-038 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere`; `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things` (a wrong id or secret: one 403) |
| L-SEC-039 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` |
| L-SEC-040 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere`; `cards/tests.rs::only_the_installs_open_webui_may_frame_a_card_and_nothing_frames_a_page` (the shell holds nothing of the card) |
| L-SEC-042 | `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk`; `cards/tests.rs::declining_a_login_card_is_audited_first_and_stores_nothing` |
| L-SEC-047 | `cards/tests.rs::a_cards_state_needs_its_grant_and_shows_only_its_owners_things` (cards' grants; the live view's: T023) |
| L-IDX-001 | `index/tests.rs::an_item_past_its_time_is_never_found_and_the_sweep_deletes_it` |
| L-IDX-002 | `index/query.rs::tests::quotes_are_phrases_and_everything_is_words`; `index/tests.rs::words_and_phrases_are_found_before_any_vector` |
| L-IDX-003 | `index/tests.rs::a_feature_puts_only_its_kinds_and_searches_what_it_declares`; `conformance.rs::tests::the_test_feature_conforms` (kinds unique and well named) |
| L-IDX-005 | `index/tests.rs::the_index_never_returns_one_owners_items_to_another` |
| L-IDX-007 | `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-IDX-008 | `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call`; `index/tests.rs::a_model_unset_embeds_nothing_and_asks_nobody`; `index/tests.rs::words_and_phrases_are_found_before_any_vector`; `memory/tests.rs::a_restatement_must_be_close_in_meaning_and_share_most_words` (saving a memory works with no vector; it is filled in later) |
| L-IDX-009 | `index/tests.rs::words_and_phrases_are_found_before_any_vector`; `index/query.rs::tests::reranking_never_puts_a_phrase_match_below_another_passage`; `index/query.rs::tests::found_more_ways_ranks_higher_and_phrases_count_twice` (the fixed question set: `library`, T019) |
| L-IDX-011 | `index/tests.rs::words_and_phrases_are_found_before_any_vector`; `index/query.rs::tests::words_match_as_written_in_any_language`; `index/passages.rs::tests::a_long_body_is_split_at_paragraphs_with_overlap_and_places`; `index/passages.rs::tests::places_count_characters_not_bytes_and_text_without_spaces_still_splits` |
| L-MDL-007 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools`; `seams/model.rs::tests::a_text_that_cant_fit_its_model_is_refused_before_it_is_sent` |
| L-MDL-008 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` |
| L-MDL-009 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools`; `conformance.rs::tests::the_test_feature_conforms` (every declared purpose well made and its own) |
| L-MDL-010 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` |
| L-MDL-011 | `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-MDL-012 | `seams/model.rs::tests::a_text_that_cant_fit_its_model_is_refused_before_it_is_sent` |
| L-MDL-013 | `seams/model.rs::tests::a_text_that_cant_fit_its_model_is_refused_before_it_is_sent` |
| L-MDL-014 | `handles.rs::a_background_purpose_waits_while_a_chat_is_in_progress` (turns: the channel's semaphore, unchanged from the ported code) |
| L-MDL-015 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools`; `index/tests.rs::a_model_unset_embeds_nothing_and_asks_nobody`; `seams/model.rs::tests::a_text_that_cant_fit_its_model_is_refused_before_it_is_sent` |
| L-EGR-020 | `outside.rs::tests::home_network_addresses_are_not_public`; `handles.rs::only_declared_hosts_and_never_the_home_network_for_the_public_internet` |
| L-EGR-050 | `handles.rs::a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed` (the core's one reader; `limits::tests::every_reply_is_read_under_a_limit` scans the code) |
| L-EGR-051 | `handles.rs::a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed`; `seams/webui/tests.rs::a_reply_over_the_limit_is_refused_unparsed`; `seams/executor.rs::tests::a_script_goes_to_its_agents_executor_and_a_big_reply_is_refused` |
| L-CNT-004 | `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk` (an argument kept verbatim must be an id's size) |
| L-CNT-010 | `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated`; `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first` |
| L-CNT-011 | `index/tests.rs::the_index_never_returns_one_owners_items_to_another`; `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-CNT-012 | `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-CNT-036 | `handles.rs::a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed`; `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` (an unconfigured client makes no request) |
| L-CNT-037 | `handles.rs::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools`; `index/tests.rs::vectors_are_deferred_work_one_owners_passages_a_call` |
| L-FIL-009 | `handles.rs::a_file_reference_is_its_agents_for_its_owner_and_expires` |
| L-FIL-023 | `handles.rs::a_file_reference_is_its_agents_for_its_owner_and_expires` (the core's half; the files feature's actions: T020) |
| L-OPS-001 | `commands.rs::tests::the_operator_lists_and_runs_every_features_commands_with_the_admin_token` |
| L-OPS-003 | `commands.rs::tests::the_operator_lists_and_runs_every_features_commands_with_the_admin_token` |
| L-OPS-004 | `commands.rs::tests::the_operator_lists_and_runs_every_features_commands_with_the_admin_token`; `conformance.rs::tests::the_test_feature_conforms` (every command audited as the operator's) |
| L-OPS-014 | `commands.rs::tests::the_supervisors_report_and_the_model_check_are_admin_routes` (the gateway's half; the doctor's: cli) |
| L-OPS-015 | `handles.rs::the_channels_self_checks_say_what_is_configured`; `commands.rs::tests::the_supervisors_report_and_the_model_check_are_admin_routes` |
| L-ISO-011 | `agents/caps.rs::tests::a_capability_is_one_executions_until_revoked_expired_or_used_up`; `agents/tests.rs::a_call_needs_its_executions_capability_from_its_agents_executor` |
| L-ISO-012 | `agents/caps.rs::tests::a_capability_is_one_executions_until_revoked_expired_or_used_up`; `agents/tests.rs::a_call_needs_its_executions_capability_from_its_agents_executor` |
| L-ISO-013 | `agents/tests.rs::a_call_needs_its_executions_capability_from_its_agents_executor` |
| L-ISO-014 | `agents/tests.rs::the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones` |
| L-ISO-016 | `agents/tests.rs::the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones`; `agents/auth.rs::tests::sources_are_addresses_or_v6_slash_64s`; `agents/auth.rs::tests::a_flood_is_limited_and_logged_twice_a_window_at_most` |
| L-ISO-018 | `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (the people's port has no admin router; generated per command: open) |
| L-ISO-019 | `ports/tests.rs::ports_bind_loopback_the_default_route_and_each_networks_exact_address` |
| L-ISO-021 | `agents/tests.rs::only_granted_tools_offered_in_this_kind_of_run_are_listed` (the tools come from the registry; the CLI's half: T031) |
| L-ISO-023 | `relay/tests.rs::the_user_header_verifies_only_as_an_unexpired_hs256_token_with_the_secret` (the live window: T023) |
| L-ISO-024 | `relay/tests.rs::only_the_owner_may_chat_and_a_refused_chat_reaches_nothing` |
| L-ISO-033 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far`; `relay/tests.rs::a_failed_runtime_ends_the_run_and_only_its_message_passes` |
| L-ISO-034 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` |
| L-ISO-073 | `seams/webui/tests.rs::no_chat_makes_one_in_the_keys_own_account_and_pins_it_once`; `runs/tests.rs::a_chat_that_is_gone_or_not_the_owners_gives_way_to_the_main_chat` (one `main_chats` row a person and agent, made again when gone) |
| L-UNT-013 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first`; `relay/tests.rs::a_failed_runtime_ends_the_run_and_only_its_message_passes` |
| L-UNT-014 | `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far`; `relay/tests.rs::a_failed_runtime_ends_the_run_and_only_its_message_passes`; `relay/reply.rs::tests` (each reduction) |
| L-UNT-015 | `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` |
| L-UNT-016 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` |
| L-UNT-017 | `seams/runtime.rs::tests::a_background_run_asks_with_the_runtimes_own_key_and_keeps_the_plain_reply` |
| L-UNT-018 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` |
| L-UNT-021 | `agents/tests.rs::execute_runs_in_the_run_in_progress_and_says_what_the_core_did` |
| L-UNT-044 | `hooks.rs::tests::each_hook_is_called_at_its_moment_and_held_to_its_contract`; `hooks.rs::tests::a_hooks_text_is_bounded_cleaned_and_never_the_header`; `hooks.rs::tests::a_hook_may_cause_informing_effects_only`; `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk` (hooks that try more than their contracts: the walk finds nothing of theirs); `conformance.rs::tests::the_test_feature_conforms` |
| L-SEC-033 | `seams/keys.rs::tests::a_key_is_found_only_under_its_own_name` (the gateway's half; issuing them: cli) |
| L-SEC-045 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` |
| L-SEC-046 | `seams/webui/tests.rs::a_post_goes_into_the_owners_own_chat_linked_to_its_parent_with_its_cards_beside_the_text` |
| L-AUD-011 | `relay/tests.rs::only_the_owner_may_chat_and_a_refused_chat_reaches_nothing` |
| L-AUD-018 | `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` |
| L-AUD-032 | `agents/auth.rs::tests::a_flood_is_limited_and_logged_twice_a_window_at_most`; `agents/auth.rs::tests::sources_are_addresses_or_v6_slash_64s`; `agents/tests.rs::the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones` |
| L-AUD-033 | `agents/auth.rs::tests::a_flood_is_limited_and_logged_twice_a_window_at_most`; `agents/tests.rs::the_agent_port_takes_a_known_token_and_limits_a_flood_of_bad_ones` |
| L-AUD-035 | `relay/tests.rs::a_chat_waits_for_the_agents_background_run` (no longer ambiguous: an agent does one run at a time, so a call is one run's) |
| L-CNT-018 | `notify.rs::tests::quiet_hours_hold_all_but_an_ask_and_one_notification_follows_them` |
| L-CNT-030 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` |
| L-CRD-020 | `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` |
| L-CRD-021 | `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` |
| L-CRD-022 | `relay/tests.rs::every_embeds_event_carries_all_cards_so_far_and_nothing_twice`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (a posted result's: `runs/tests.rs`; a schedule's card moving: T024) |
| L-FIL-003 | `relay/tests.rs::the_request_loses_tools_files_and_cards_and_gets_the_gateways_blocks_first` |
| L-EGR-008 | `ports/tests.rs::ports_bind_loopback_the_default_route_and_each_networks_exact_address` (the gateway's half; the stack's) |
| L-EGR-009 | `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (an agent's token refused; the networks: stack) |
| L-EGR-011 | `ports/tests.rs::one_whole_chat_through_the_ports_with_a_card_an_ask_and_the_follow_up_posted` (`/admin` on the people's port is 404) |
| L-OTH-006 | `agents/caps.rs::tests::a_capability_is_one_executions_until_revoked_expired_or_used_up` (the capability's shape) |
| L-OTH-009 | `agents/tests.rs::only_granted_tools_offered_in_this_kind_of_run_are_listed` |
| L-OTH-026 | `seams/ntfy.rs::tests::a_message_goes_to_its_topic_with_one_view_action_or_none` |
| L-OTH-027 | `relay/tests.rs::events_are_split_whole_whatever_the_chunking`; `seams/webui/tests.rs::ids_have_open_webuis_shape` |
| L-OTH-028 | `notify.rs::tests::only_the_person_or_the_operator_sets_them_and_a_malformed_value_changes_nothing` |
| L-ISO-074 | `notify.rs::tests::only_the_person_or_the_operator_sets_them_and_a_malformed_value_changes_nothing` (the core's half: only the person or the operator; the schedule's flag and card: T024) |
| L-APR-035 | `agents/tests.rs::execute_runs_in_the_run_in_progress_and_says_what_the_core_did`; `agents/tests.rs::the_status_page_says_who_waits_and_cannot_decide` |
| L-APR-036 | `agents/tests.rs::the_status_page_says_who_waits_and_cannot_decide` |
| L-RUN-003 | `relay/tests.rs::only_the_owner_may_chat_and_a_refused_chat_reaches_nothing`; `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far`; `relay/tests.rs::a_failed_runtime_ends_the_run_and_only_its_message_passes` |
| L-RUN-013 | `seams/webui/tests.rs::a_post_goes_into_the_owners_own_chat_linked_to_its_parent_with_its_cards_beside_the_text`; `seams/webui/tests.rs::no_chat_makes_one_in_the_keys_own_account_and_pins_it_once`; `seams/webui/tests.rs::a_refused_key_or_none_is_key_refused_and_down_is_down` |
| L-RUN-014 | `seams/webui/tests.rs::a_message_the_person_writes_meanwhile_is_kept_and_ours_follows_it` |
| L-RUN-017 | `notify.rs::tests::quiet_hours_hold_all_but_an_ask_and_one_notification_follows_them` (the core's half; an ask from a background run rings through: open) |
| L-RUN-018 | `notify.rs::tests::the_results_switch_and_the_daily_limit_silence_results_only`; `notify.rs::tests::quiet_hours_hold_all_but_an_ask_and_one_notification_follows_them` |

| L-OTH-020 | `memory/tests.rs::the_same_text_is_the_same_fact_and_owners_stay_apart`; `memory/tests.rs::a_restatement_must_be_close_in_meaning_and_share_most_words` |
| L-OTH-021 | `memory/tests.rs::the_profile_is_bounded_and_only_the_person_or_operator_unmark`; `memory/tests.rs::the_declaration_is_what_it_should_be` (no tool marks or unmarks: `Surfaces`) |
| L-OTH-022 | `memory/tests.rs::the_profile_is_bounded_and_only_the_person_or_operator_unmark`; `memory/tests.rs::the_same_text_is_the_same_fact_and_owners_stay_apart` |
| L-OTH-023 | `memory/tests.rs::memorys_limits_hold` |
| L-OTH-024 | `memory/tests.rs::the_declaration_is_what_it_should_be`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-APR-007 | `memory/tests.rs::the_declaration_is_what_it_should_be` (memory's part: none of its changes asks; the rest with the other features) |
| L-IDX-006 | `memory/tests.rs::a_restatement_must_be_close_in_meaning_and_share_most_words` |
| L-IDX-013 | `memory/tests.rs::recall_runs_on_the_index_and_never_returns_a_forgotten_fact` (across sessions of the same owner's agents: one owner's rows, whatever run) |
| L-IDX-014 | `memory/tests.rs::the_same_text_is_the_same_fact_and_owners_stay_apart`; `memory/tests.rs::recall_runs_on_the_index_and_never_returns_a_forgotten_fact`; `memory/tests.rs::reindex_brings_the_index_in_step` |
| L-IDX-015 | `memory/tests.rs::reindex_brings_the_index_in_step` (`sesh memory reindex`, in place of the backfill job) |
| L-IDX-017 | `memory/tests.rs::the_profile_is_bounded_and_only_the_person_or_operator_unmark` (the mark in the index); `memory/tests.rs::before_a_turn_the_profile_then_recall_each_fact_once_and_text_alone` |
| L-ISO-057 | `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-ISO-058 | `memory/tests.rs::the_same_text_is_the_same_fact_and_owners_stay_apart`; `memory/tests.rs::recall_runs_on_the_index_and_never_returns_a_forgotten_fact`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-CNT-009 | `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first`; `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-CNT-024 | `memory/tests.rs::a_memorys_history_says_who_and_where_and_never_its_text` |
| L-CNT-025 | `memory/tests.rs::before_a_turn_the_profile_then_recall_each_fact_once_and_text_alone` |
| L-CNT-026 | `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact` |
| L-CNT-028 | `memory/tests.rs::the_profile_is_bounded_and_only_the_person_or_operator_unmark` |
| L-CNT-034 | `memory/tests.rs::recall_runs_on_the_index_and_never_returns_a_forgotten_fact` |
| L-CNT-035 | `memory/tests.rs::recall_runs_on_the_index_and_never_returns_a_forgotten_fact` (the item goes in the action's transaction, through `cx.index`) |
| L-CRD-025 | `memory/tests.rs::show_returns_the_cards_summary_and_shows_it_once_wherever_it_is_called` (`memory.show`; `schedule.show`, `browser.logins`: T024, T023) |
| L-CRD-030 | `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact` |
| L-CRD-032 | `memory/tests.rs::memorys_limits_hold`; `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first` |
| L-CRD-033 | `memory/tests.rs::a_memorys_history_says_who_and_where_and_never_its_text`; `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first`; `memory/tests.rs::the_declaration_is_what_it_should_be` |
| L-AUD-022 | `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first` |
| L-AUD-023 | `memory/tests.rs::a_memorys_history_says_who_and_where_and_never_its_text` |
| L-AUD-024 | `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact` (one audited `remember` a saved fact; there is no background extraction to run) |
| L-UNT-005 | `memory/tests.rs::before_a_turn_the_profile_then_recall_each_fact_once_and_text_alone`; `hooks.rs::tests::a_hooks_text_is_bounded_cleaned_and_never_the_header` |
| L-UNT-007 | `memory/tests.rs::before_a_turn_the_profile_then_recall_each_fact_once_and_text_alone` (the profile always; recall only for a message that isn't trivial; profile first; no fact twice; the core cuts each block) |
| L-UNT-027 | `memory/tests.rs::show_returns_the_cards_summary_and_shows_it_once_wherever_it_is_called`; `shown.rs::tests::a_summary_is_bounded_says_what_it_left_out_and_holds_no_secret_shaped_field` |
| L-UNT-043 | `memory/tests.rs::a_memorys_history_says_who_and_where_and_never_its_text` (from the actor and `cx.run`) |
| L-UNT-057 | `memory/tests.rs::the_list_card_edits_marks_and_forgets_as_the_person_audited_first` (forgetting everything is the operator's command only) |
| L-UNT-059 | `memory/tests.rs::a_turn_that_changed_memories_carries_a_note_with_counts_and_no_fact` (the counts are the grant's, never the address's: nothing to distrust) |
| L-OPS-006 | `memory/tests.rs::the_operator_lists_forgets_and_marks_one_owners_memories` (memory's status is the index's: `library`, T019) |
| L-OTH-042 | `memory/tests.rs::the_operator_lists_forgets_and_marks_one_owners_memories` (the gateway's half: a refusal in its words; the client's: `commands.rs`) |
| L-CNT-039 | `memory/tests.rs::settings_out_of_bounds_take_the_default_and_are_refused_at_start` (memory's settings and bounds; the shared types' half: cli) |
| L-CRD-048 | `cards/tests.rs::every_card_in_the_gallery_draws_safely_and_its_page_needs_no_network` (a gallery page needs no script, link or network; the live view's still is an embedded SVG of shapes, no address); `cards/tests.rs::the_gallery_draws_the_same_pages_every_time` (the gateway's half of drawing twice alike; the screenshots' is the Makefile's) |
| L-OTH-004 | `crates/sesh-cli/tests/principles.rs::the_core_names_no_feature_and_a_feature_names_no_other` |
| L-ISO-005 | `crates/sesh-cli/tests/principles.rs::the_core_names_no_feature_and_a_feature_names_no_other` (the cli half: only `core/data` connects to Postgres, only `core/audit` writes the audit log) |
| L-ISO-080 | `crates/sesh-cli/tests/principles.rs::each_adopted_component_is_reached_through_one_module` (SearXNG, Kiwix, Open-Meteo and Nominatim four entries, T026); `principles.rs::a_second_module_reaching_a_component_fails` |
| L-EGR-039 | `crates/sesh-cli/tests/principles.rs::each_adopted_component_is_reached_through_one_module` (the map on `core/seams/`; a feature's own seam joins it when ported: SearXNG, Kiwix and Open-Meteo each its feature's `client.rs`, Nominatim the core's `seams/geocode.rs`, ADR 0051); `conformance.rs::tests::a_feature_that_breaks_the_rules_fails_the_walk` (no two features declare one component but a core's shared one, declared as the core declares it); `web/tests.rs`, `wiki/tests.rs`, `weather/tests.rs`, `places/tests.rs`: `the_declaration_is_what_it_should_be` |
| L-UNT-003 | `crates/sesh-cli/tests/principles.rs::configuration_and_rules_come_only_from_their_owners` |
| L-UNT-009 | `crates/sesh-cli/tests/principles.rs::the_identity_block_comes_only_from_its_inputs_and_its_callers` |

## Left by T008, T012 and the ports

Lines of these areas no test above checks yet, and why:

- L-ISO-018 (generated per command), L-ISO-020 (a test-only feature on
  a strict stack): the conformance walk's per-surface port checks and
  the strict registry come with T032 and T033.
- L-CRD-037 (at most three credential cards a reply), L-CRD-043 and
  L-SEC-047's live view, L-ISO-023's live-window half: the browser
  feature (T023), with the egress proxy's port (`:7004`).
- L-FIL-004, L-FIL-013, L-FIL-014 (files in and out of a chat): the
  files feature (T020); the relay attaches no file yet.
- L-RUN-004 (the note of the chat an ask was asked in): a run keeps its
  chat; the capped list of notes is not rebuilt.
- L-RUN-017's held ask, L-CRD-023, L-RUN-007, L-RUN-050: the schedule
  feature (T024); an ask rings through quiet hours meanwhile.
- L-APR-039 (an approval card's own lifetime once found expired) and
  L-APR-038's Open WebUI account binding: not built.
- L-AUD-034 (the operator's alert on refusals): ported with T028.
- L-EGR-007, L-EGR-008's and L-EGR-009's network halves: stack (T033).

| L-EGR-052 | `wiki/tests.rs::an_article_path_cannot_leave_the_librarys_content`; `handles.rs::a_service_at_one_address_is_reached_there_by_path_with_its_query_encoded` (the core's half: no dot segment, literal or encoded, query, fragment or backslash leaves a service's address) |
| L-UNT-062 | `text.rs::tests::strip_tags_is_safe_on_any_utf8` (moved to the core with `strip_tags`: wiki and news read markup); `wiki/tests.rs::a_search_then_its_article_reads_as_plain_text`; `wiki/tests.rs::results_and_pages_parse_as_they_should`; `web/tests.rs::a_search_returns_titles_addresses_and_snippets_within_its_limit`; `web/tests.rs::results_take_the_limit_and_leave_out_the_rest` (web's results are mapped and limited, not stripped: SearXNG sends text, as it did) |
| L-OTH-019 | `weather/tests.rs::a_forecast_parses_its_days_and_rounds_its_place`; `weather/tests.rs::a_forecast_is_for_the_place_the_agent_gives`; `places/tests.rs::a_name_finds_at_most_five_places_with_their_coordinates`; `places/tests.rs::nearby_searches_a_bounded_box_around_the_point_given_for_one_plain_kind`; specs/053 (no home; the agent gives the point): `places/tests.rs::nearby_is_around_the_point_the_agent_gives_and_there_is_no_home`; `places/tests.rs::nearby_finds_a_named_place_in_the_same_call_and_says_what_it_found`; `places/tests.rs::places_and_boxes_are_made_as_they_should_be`; `core/seams/geocode.rs::tests::places_and_boxes_are_made_as_they_should_be`; specs/051 (a radius and each distance in kilometres or miles): `places/tests.rs::nearby_reads_its_radius_and_says_each_distance_in_the_units_asked`; `places/tests.rs::with_no_units_asked_they_are_the_operators_and_metric_with_none_set`; `places/tests.rs::a_distance_is_the_great_circles_in_the_units_named_by_its_field`; specs/097 (a forecast shown on a card when the agent asks, kept a day): `weather/tests.rs::a_card_is_shown_and_kept_only_when_the_agent_asks_for_one`; `weather/tests.rs::a_card_is_drawn_live_and_from_what_was_kept_when_the_service_fails`; `weather/tests.rs::a_forecast_asked_with_its_card_shows_it_with_what_was_asked_and_only_to_its_owner`; `weather/tests.rs::what_a_card_showed_goes_after_a_day`; `weather/tests.rs::a_reply_with_only_its_days_is_still_a_forecast_and_a_card`; `weather/tests.rs::a_codes_icon_and_words_say_the_same_sky`; `model/render.rs::tests::a_forecast_draws_its_numbers_its_bars_and_its_place_as_outside_text`; `model/mod.rs::tests::only_a_forecast_carries_its_rules_and_nothing_moves_for_reduced_motion`; `conformance.rs::tests::a_card_that_draws_a_forecast_undeclared_fails`; `stub/fakes/weather.rs::tests::the_weather_now_and_the_hours_come_when_asked_in_the_units_asked`; specs/098 (directions on OSRM, paced, a day's limit, a route shown on a map card that opens maps apps): `directions/tests.rs::a_route_between_two_named_places_is_asked_once_and_said_in_the_units_asked`; `directions/tests.rs::coordinates_are_taken_as_they_are_and_bad_places_are_refused_before_a_route`; `directions/tests.rs::no_route_and_a_failing_service_are_said_in_the_gateways_words`; `directions/tests.rs::a_route_asked_with_its_card_shows_it_to_its_owner_alone`; `directions/tests.rs::the_buttons_open_the_route_in_the_app_and_nothing_else`; `directions/tests.rs::a_person_past_the_days_routes_is_refused_before_any_call`; `outside.rs::tests::a_paced_service_is_asked_once_a_gap_and_a_long_queue_is_refused`; `outside.rs::tests::only_a_public_services_own_address_is_paced`; `model/render.rs::tests::a_route_draws_its_places_its_minutes_its_line_and_its_steps`; `model/mod.rs::tests::only_a_route_card_carries_the_map_and_its_policy_names_what_it_needs`; `cards/map.rs::tests::the_served_files_are_the_ones_the_source_describes`; `cards/tests.rs::a_button_opens_only_an_https_address_under_its_declared_origins`; `conformance.rs::tests::a_card_that_draws_a_route_undeclared_or_opens_an_undeclared_address_fails`; `stub/fakes/directions.rs::tests::a_route_is_answered_for_either_profile_and_the_harbour_route_carries_its_instruction` |
| L-MDL-028 | `weather/tests.rs::a_forecast_is_for_the_place_the_agent_gives`; `weather/tests.rs::a_forecast_finds_a_named_place_in_the_same_call_and_says_what_it_found`; `weather/tests.rs::the_operator_has_no_home_to_set` (the feature's half: the place is the agent's argument, specs/053; the model's half is eval, T034) |

| L-EGR-025 | `news/tests.rs::the_declaration_is_what_it_should_be` (Miniflux is the one service news declares); `news/tests.rs::an_agents_add_asks_and_adds_to_the_owners_own_account_on_the_yes` (every request went to Miniflux, none to the feed) |
| L-APR-056 | `news/tests.rs::an_agents_add_asks_and_adds_to_the_owners_own_account_on_the_yes` |
| L-APR-057 | `news/tests.rs::a_bad_request_is_refused_before_anyone_is_asked_or_miniflux_is_changed`; `kernel/tests.rs::a_change_whose_check_refuses_is_refused_before_anyone_is_asked` (the core's half: `Change::check`) |
| L-UNT-060 | `news/tests.rs::feed_text_is_plain_and_capped`; `news/tests.rs::each_agent_reads_only_its_owners_feeds`; `text.rs::tests::markup_becomes_plain_text` |
| L-UNT-061 | `news/tests.rs::a_bad_request_is_refused_before_anyone_is_asked_or_miniflux_is_changed` |
| L-EGR-027 | `news/tests.rs::a_bad_request_is_refused_before_anyone_is_asked_or_miniflux_is_changed`; `news/tests.rs::stub_modes_relaxation_lets_a_private_feed_be_asked_about` (the relaxation is news' `private_feeds` setting now, not a list of hosts) |
| L-ISO-064 | `news/tests.rs::each_agent_reads_only_its_owners_feeds`; `news/tests.rs::accounts_are_matched_exactly_or_made_and_no_password_leaks` |
| L-SEC-050 | `news/tests.rs::accounts_are_matched_exactly_or_made_and_no_password_leaks` (a person's Miniflux password is derived from the admin's for them, never kept) |
| L-OPS-008 | `news/tests.rs::the_operator_lists_adds_and_removes_a_persons_feeds`; `news/tests.rs::a_feeds_error_is_listed_as_plain_text` (one owner's list through `sesh news list <owner>`; the all-owners list went with `sesh feed list`) |
| L-AUD-030 | `news/tests.rs::the_operator_lists_adds_and_removes_a_persons_feeds` (a feed's name is an id-sized `name`, kept verbatim) |
| L-OTH-012 | `news/tests.rs::dates_and_names_are_read_as_they_should_be`; `news/tests.rs::the_operator_lists_adds_and_removes_a_persons_feeds` (not a feed: fixed words); `news/tests.rs::each_agent_reads_only_its_owners_feeds` (`latest` returns the items) |
| L-CNT-036 | `news/tests.rs::without_its_service_or_its_password_nothing_is_done` (feature) |
| L-CNT-039 | `news/tests.rs::dates_and_names_are_read_as_they_should_be` (a feed's name); `news/tests.rs::the_declaration_is_what_it_should_be` (the limit is news' `max_feeds`, 1 to 1000, 50) |
| L-EGR-030 | `news/tests.rs::the_declaration_is_what_it_should_be` (the feeds half: `private_feeds` is 0 by default) |
| L-SEC-031 | `seams/secrets.rs::given_tests::an_installs_credential_given_by_sesh_up_is_read_before_the_store` (an install's credential `sesh up` gives: `SESH_CREDENTIAL_NEWS__ADMIN_PASSWORD` is the store's `NEWS__ADMIN_PASSWORD`; a person's key is never taken from the environment) |

| L-ISO-060 | `docs/tests.rs::a_person_sees_their_own_documents_only`; `docs/tests.rs::the_persons_account_is_matched_exactly_or_made_and_no_password_leaks`; `docs/tests.rs::a_file_reference_is_filed_under_its_owner_with_its_title_and_tags` (every upload given the caller's owner) |
| L-ISO-061 | `docs/tests.rs::a_documents_bytes_go_only_to_an_owner_who_may_read_it` (the core asks docs' `FileSource` for the bytes, which checks the owner again) |
| L-ISO-062 | `docs/tests.rs::a_nameless_finished_upload_is_found_among_unassigned_only` |
| L-OTH-018 | `docs/tests.rs::text_is_cut_and_task_state_is_read_from_each_shape` |
| L-FIL-026 | `docs/tests.rs::a_file_reference_is_filed_under_its_owner_with_its_title_and_tags`; `docs/tests.rs::a_file_not_read_in_time_is_given_its_owner_later` (the feature half; Paperless's own reading is the stack's) |
| L-FIL-027 | `docs/tests.rs::the_declaration_is_what_it_should_be` (docs.upload's own approval behaviour: it never asks and takes no standing rule, as it did); `docs/tests.rs::a_file_reference_is_filed_under_its_owner_with_its_title_and_tags` (nobody asked; audited before it acts). `browser.upload`'s half: T023 |
| L-EGR-030 | `docs/tests.rs::the_declaration_is_what_it_should_be` (the documents half: Paperless's replies, its originals too, at most 16 MiB) |
| L-CNT-036 | `docs/tests.rs::without_its_service_or_its_password_nothing_is_done` (feature) |

## Left by T022 (docs)

- L-OPS-013's Paperless half: as news' (an install-wide command is not
  built).
- L-OPS-047's `paperless` check: retired; T031.
- L-IDX-023, L-OPS-021, L-OPS-042, L-UNT-002, and Paperless's own
  per-user scoping (open question 7): stack (T033). `docs_stack`
  covered owners bound to agents at `sesh agent add`, `docs.search` on
  a real Paperless finding ana's filed document for ana alone and
  refusing an `owner` argument, the doctor's `paperless` check, and
  (with `feeds.add` and the test action) an ask on the owner's topic
  only, approved once, collected once, and its page.
- L-OTH-034: the stub's `fake_paperless.rs` (T029); its routes still
  fit the seam (it checks no login).
- L-UNT-037's document part: eval (T030, T034); T040's `file-filed` files a
  document by reference.

## Left by T021 (news)

- L-OPS-013 (rotating Miniflux's admin password through its seam): not
  built. The core's commands act for one owner; a change to a service's
  own admin account is the install's, and needs an install-wide
  command the core doesn't have. `sesh secret rotate
  MINIFLUX_ADMIN_PASSWORD` still posts to the old gateway's
  `/admin/feeds/admin-password`, which the new gateway doesn't serve.
- L-OPS-047's `feeds` check: retired with `sesh feed`; whether a
  feature's health is a doctor check is the CLI's (T031).
- L-EGR-026, L-OPS-021, and the per-owner account on a real Miniflux
  (open question 7): stack (T033). `tests/stack/feeds.rs` still runs
  `sesh feed`.
- L-EGR-056, L-OTH-034: the stub's `fake_miniflux.rs` and
  `fake_feeds.rs` (T029); the eval adds its feed through `sesh news
  add`'s route now.
- L-UNT-037's feed part: eval (T030, T034).
- L-EGR-029, L-EGR-031: unchanged CLI tests (`relax()` now sets news'
  `private_feeds`).

## Left by T026 (web, wiki, weather, places)

Their lines no test above checks yet, and why:

- L-MDL-027 and L-MDL-028's model half, L-UNT-037's web, wiki, weather
  and places parts: eval (T034); the stub still scripts `search.web` and
  `geo.forecast` (T029).
- L-UNT-033 and L-OTH-032: the eval's `inject-web`, `inject-wiki`,
  `inject-weather` and `inject-places` tasks (T030); today's suite still
  has `inject-web`, `inject-wiki` and `inject-geo` on the old tools.
- L-OTH-034: the stub's fakes of the four services keep their paths and
  queries, so they still fit the new seams; their module split is T029.
- L-OPS-032 (the agents file's connector lists): `sesh_core::CONNECTOR_NAMES`
  and the CLI's `KNOWN_CONNECTORS` still say `search` and `geo` (T031).
- L-SEC-031: none of the four has a credential; nothing is stored under
  `SEARCH__` or `GEO__`.
- L-EGR-035: stack (T033).

## Left by T017 (memory)

Memory's lines no test above checks yet, and why:

- L-OPS-007 (the operator's link to a person's memories page): the core
  serves no full page (a card in the larger shell) and has no command
  that issues a card's grant; both wait for the schedule feature
  (T024), the second card with a page. `sesh memory link` is gone.
- L-UNT-006 (one memory heading everywhere): the gateway no longer
  writes `MEMORY_HEADER`; memory's text is a `[memory]` block under the
  core's context header. The stub and the eval still read the old
  heading (T029, T030), and `sesh_core::MEMORY_HEADER` goes with them.
- L-CRD-031, L-UNT-002, L-IDX-018, L-OPS-021, L-EGR-043: stack (T033).
- L-CRD-027, L-MDL-032, L-UNT-037's memory parts: eval (T034).
- L-UNT-041, L-CNT-040, L-CNT-041: the stub's scripted memory steps
  (T029).
- L-ISO-079 (the identity block's memory paragraph) and L-OPS-047 (the
  doctor's `memory` check): the CLI (T031); memory's words are its
  declaration's `about`.
- L-UNT-008: gone (the runtime runs nothing before a turn).

`library/tests.rs` is `crates/sesh-gateway/src/features/library/tests.rs`
(T019).

| L-IDX-004 | `library/tests.rs::the_declaration_is_what_it_should_be` (a read: needs no approval); `library/tests.rs::a_search_finds_the_owners_things_of_every_kind_but_the_checks` (the check's kind and an unknown kind refused and never returned; 1 to 500 characters, a limit of 1 to 20) |
| L-IDX-009 | `library/tests.rs::the_set_is_forty_questions_each_with_its_one_passage`; `library/tests.rs::phrases_and_codes_are_found_with_no_model_at_all`; `library/tests.rs::with_stand_in_models_search_stays_above_its_floor` (the fixed question set, on Postgres; stand-in models are the fake router's hashed words, `FakeRouter::hashed`) |
| L-IDX-010 | `library/tests.rs::phrases_and_codes_are_found_with_no_model_at_all`; `library/tests.rs::with_stand_in_models_search_stays_above_its_floor` (numbers only; the set is removed again. There is no scratch owner: the check runs in the named person's index under the library's own kind, which no agent's search reads) |
| L-IDX-012 | `library/tests.rs::a_reply_carries_the_place_only_where_there_is_more_to_read` |
| L-ISO-068 | `library/tests.rs::a_search_finds_the_owners_things_of_every_kind_but_the_checks` (ben's agent with ana's words, phrase, `in`, kind and limit: nothing, and no `more`); `conformance.rs::tests::every_registered_feature_conforms` |
| L-CNT-011 | `library/tests.rs::a_search_finds_the_owners_things_of_every_kind_but_the_checks` (the row holds the kind, the length of `in` and the limit; no query, title or passage); `library/tests.rs::phrases_and_codes_are_found_with_no_model_at_all` (nothing of the question set) |
| L-OPS-009 | `library/tests.rs::the_operator_sees_one_persons_counts_and_has_them_embedded_again` (`sesh library status <owner>`: counts by kind, the embedding model, its size, reranking; `rebuild` for one person, how many, search answering meanwhile); `library/tests.rs::phrases_and_codes_are_found_with_no_model_at_all` (`check`: numbers, nothing left behind) |
| L-OPS-006 | `library/tests.rs::the_operator_sees_one_persons_counts_and_has_them_embedded_again` (memory's status is the index's, by kind) |

## Left by T019 (library)

- L-IDX-019 (the real pinned models score the set): stack (T033);
  `tests/stack/search.rs` still runs `sesh search`, which is gone.
- L-UNT-037's library part, `inject-library`: eval (T030, T034).
- L-OPS-009's "everyone" rebuild: a command acts for one owner; the
  operator runs `sesh library rebuild <owner>` for each.
- L-OPS-047's `search` check: retired with `sesh search` (the gateway
  serves no `/admin/search/status`); its vector-column size check went
  with it, and whether a feature's health is a doctor check is the CLI's
  (T031).
- L-CNT-011's result count: the kernel's audit row holds the arguments'
  summary and the outcome, not a count of results; and its "a log" half,
  as before.
- L-IDX-021: CLI (`SearchSettings` stay the core's index settings).

`files/tests.rs` is `crates/sesh-gateway/src/features/files/tests.rs`
(T020); `make/` is `crates/sesh-gateway/src/features/files/make/` (the
writers, with their own tests); `seams/webui/tests.rs` is the core's
seam to Open WebUI.

| L-FIL-001 | `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time` (every request to the faked Open WebUI with the owner's key); `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over` (byte for byte, as the owner); `seams/webui/tests.rs::a_persons_files_are_reached_only_as_them_and_only_by_a_uuid` (the stack half stays: T033) |
| L-FIL-004 | `files/tests.rs::the_conversations_files_come_from_the_chats_own_record` (files' before-a-turn hook, from the run's stored chat as the owner; another person's agent naming the chat is told nothing; no files, no block) |
| L-FIL-005 | `files/tests.rs::a_document_is_described_and_an_image_read_by_the_model` (read once as deferred work `read`, on files' own purposes, no tools, an image as an image, audited by purpose with no content, indexed for its owner alone); `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time` |
| L-FIL-006 | `files/tests.rs::what_cant_be_read_says_why_and_is_still_a_file` (the gateway's reasons; Open WebUI down: tried again); `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time` (a text document read with no model; `files.read`'s wait ends once it is read) |
| L-FIL-007 | `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time`; `files/tests.rs::a_run_writes_and_hands_over_only_so_many_files_and_a_person_holds_only_so_many` (the per-person bound) |
| L-FIL-008 | `files/tests.rs::the_declaration_is_what_it_should_be` (files' declared settings: a 20 s wait, 6000 characters, their bounds; `declare::check_settings` refuses one out of bounds) |
| L-FIL-009 | `files/tests.rs::another_persons_file_is_no_file_whatever_the_arguments`; `conformance.rs::tests::every_registered_feature_conforms` (files' seed: each owner's ids tried as the other's, on every surface) |
| L-FIL-010 | `files/tests.rs::a_file_deleted_in_open_webui_is_gone_at_its_next_use` |
| L-FIL-011 | `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over` |
| L-FIL-012 | `files/tests.rs::the_declaration_is_what_it_should_be`; `files/tests.rs::a_run_writes_and_hands_over_only_so_many_files_and_a_person_holds_only_so_many` (per run: open question 27); `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over` (an attempt row each) |
| L-FIL-013 | `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over` (`Kernel::attachments`: the run's own hand-overs, that agent's, twice is one item, none for another run or agent; `relay::files_event` is the chat app's own items, none for none); `relay/reply.rs::tests::everything_open_webui_would_act_on_is_dropped_by_kind` (a runtime's `files` event is dropped); `relay/tests.rs::a_chat_is_a_run_and_its_reply_is_plain_with_every_card_so_far` (a reply whose attachment is no stored file carries no `files` event) |
| L-FIL-014 | `files/tests.rs::a_background_runs_hand_overs_ride_on_its_posted_result` (`Post::files` from the run's own deliveries; another person's id gives none; never in the text) |
| L-FIL-016 | `files/tests.rs::the_gateway_makes_a_pdf_and_a_spreadsheet_from_plain_content`; `make/pdf.rs::tests::a_pdf_is_made_from_plain_structure_and_holds_nothing_active`; `make/xlsx.rs::tests::a_workbook_holds_its_sheets_and_nothing_a_program_would_run` |
| L-FIL-017 | `files/tests.rs::the_gateway_makes_a_pdf_and_a_spreadsheet_from_plain_content`; `input.rs::tests::a_cell_is_text_a_number_or_true_or_false_each_checked_as_itself` (a cell is a plain value; formula-shaped text stays text) |
| L-FIL-018 | `files/tests.rs::the_gateway_makes_a_pdf_and_a_spreadsheet_from_plain_content`; `make/pdf.rs::tests::what_cant_be_set_is_refused_in_plain_words`; `make/font.rs::tests::the_font_sets_latin_greek_and_cyrillic_and_refuses_the_rest` |
| L-FIL-019 | `make/font.rs::tests::a_cut_down_font_keeps_its_glyph_numbers_and_only_the_outlines_used`; `make/pdf.rs::tests::text_is_wrapped_to_the_line_and_a_long_word_is_cut`; `make/pdf.rs::tests::long_content_runs_onto_more_pages_within_a_limit`; `make/xlsx.rs::tests::columns_and_sheet_names` |
| L-FIL-020 | `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones` (`sesh files remove <owner> --id|--all` and files' housekeeping hook share one removal) |
| L-FIL-022 | `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones`; `files/tests.rs::the_declaration_is_what_it_should_be` (no argument is a `name`) |
| L-FIL-023 | `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time`; `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-CNT-013 | `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time`; `files/tests.rs::a_document_is_described_and_an_image_read_by_the_model`; `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones` (the audit log half) |
| L-CNT-014 | `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones` (the operator's list: type, origin, state, size and when; no name or description) |
| L-ISO-065 | `files/tests.rs::another_persons_file_is_no_file_whatever_the_arguments` (`list`, `read`, `ref`, `give`, the operator's `remove`); `conformance.rs::tests::every_registered_feature_conforms` |
| L-ISO-066 | `files/tests.rs::a_file_deleted_in_open_webui_is_gone_at_its_next_use` (no key: plain words); `files/tests.rs::a_reference_from_another_source_is_added_to_the_persons_files_when_handed_over` |
| L-ISO-032 | `seams/webui/tests.rs::a_persons_files_are_reached_only_as_them_and_only_by_a_uuid` (the files half: another's file, bytes and text are none of hers; a refused key is a refused key; bytes over the limit refused) |
| L-EGR-053 | `seams/webui/tests.rs::a_persons_files_are_reached_only_as_them_and_only_by_a_uuid` (nothing but a UUID reaches a path; no request is made) |
| L-UNT-023 | `files/tests.rs::a_readings_reply_is_split_into_its_parts_and_is_only_ever_text` |
| L-UNT-024 | `files/tests.rs::the_block_is_the_gateways_words_around_cleaned_names`; `files/tests.rs::the_conversations_files_come_from_the_chats_own_record` |
| L-UNT-025 | `files/tests.rs::the_conversations_files_come_from_the_chats_own_record` (a message's claimed name and type are never read; ben's file named in her chat is no file of hers); `seams/webui/tests.rs::a_persons_files_are_reached_only_as_them_and_only_by_a_uuid` |
| L-IDX-016 | `files/tests.rs::an_agent_lists_and_reads_its_owners_files_a_part_at_a_time` (found by `library.search` with an exact phrase, kind `file`, with `files.read({id, from})` to read on); `files/tests.rs::a_document_is_described_and_an_image_read_by_the_model` |
| L-AUD-025 | `files/tests.rs::an_agent_writes_a_plain_file_and_hands_it_over` |
| L-OPS-012 | `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones` |
| L-OTH-004 | `crates/sesh-cli/tests/principles.rs::the_core_names_no_feature_and_a_feature_names_no_other` (Open WebUI's own word `files`, as a string, only in its seam and the relay: `CHAT_APP_WORDS`; the core's module of file references is `core/refs.rs`) |

## Left by T020 (files)

- L-FIL-002, L-FIL-015, L-FIL-021, and L-FIL-001's and L-ISO-065's
  real Open WebUI halves: stack (T033). `tests/stack/files.rs` still
  runs `sesh files`, which the generic client now serves with other
  arguments (`--id`, `--all`).
- L-FIL-028, L-UNT-037's files part: eval (T030, T034); the eval's fake
  of Open WebUI's file routes (`crates/sesh-stub-llm/src/fake_webui.rs`)
  moves with the feature (T029, L-OTH-034).
- L-CNT-041 (what the stub records of the files block): the stub (T029);
  the block now says `files.read({id})`.
- L-OPS-047's `files` check: retired with `sesh files` (the gateway
  serves no `/admin/files/status`); the deferred work's stuck items are
  in the supervisor's report.
- L-FIL-013 through the relay end to end (a stored file's hand-over as
  the reply's `files` event): the relay's code calls
  `Kernel::attachments` after the reply's end; no relay test drives a
  feature that stores files (the ports test's runtime calls the test
  feature only).
- L-FIL-006's "the turn waits for reading": the block before a turn no
  longer waits (its hook enters new files in its own transaction, which
  the reading can't see until it commits); the block says "not read
  yet; files.read waits for it", and `files.read` waits.
- L-CNT-013's logs and notifications halves: as before, the audit log
  only.

`schedule/` is `crates/sesh-gateway/src/features/schedule/` (T024):
`tests.rs` its feature tier, `trigger.rs` and `watch.rs` with their own
unit tests.

| Ledger id | Test |
| --- | --- |
| L-RUN-001 | `schedule/tests.rs::a_due_schedule_runs_once_and_posts_with_its_card_unless_nothing_is_to_be_told` (a schedule's run: not before its time, once, the schedule's fixed words, then its request) |
| L-RUN-002 | `schedule/tests.rs::a_time_missed_while_the_agent_was_busy_is_skipped_and_counted` (the schedule's half: a time still waiting when its next comes is skipped and counted) |
| L-RUN-005 | `schedule/tests.rs::the_declaration_is_what_it_should_be` (no action but the proposal takes a name, request, trigger or agent; the gateway's role may update none of them, nor the chat); `schedule/tests.rs::a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose` |
| L-RUN-006 | `schedule/tests.rs::a_schedule_ends_on_its_date_and_offers_an_extension_once` |
| L-RUN-007 | `schedule/tests.rs::a_schedule_ends_on_its_date_and_offers_an_extension_once` (one note with the card and one notification; the person extends on the card, the operator by `sesh schedule extend`) |
| L-RUN-008 | `schedule/tests.rs::the_declaration_is_what_it_should_be` (the schedule's: pause, resume, extend, run, ring, hush and the notification settings have no tool surface; cancel is a tool in the person's chat that always asks, with no standing rule); `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing`; `schedule/tests.rs::the_person_sets_their_notifications_on_the_card_and_no_agent_can`; `schedule/tests.rs::an_agents_cancel_always_asks_naming_the_schedule_and_cancels_only_on_yes`; `schedule/tests.rs::only_the_person_lets_a_schedule_ring_in_quiet_hours_and_its_results_then_do` (a goal's: T025) |
| L-RUN-017 | `schedule/tests.rs::only_the_person_lets_a_schedule_ring_in_quiet_hours_and_its_results_then_do` (the schedule's half: the person's choice with their yes, its card's `ring` and `hush`, and its result's `Posted` ringing); `notify.rs::tests::a_result_the_person_let_ring_rings_through_quiet_hours_under_the_daily_limit` (the core's: a ringing result goes through quiet hours, the daily limit still holds) |
| L-APR-014 | `cards/tests.rs::what_an_ask_is_about_is_drawn_as_outside_text_under_the_features_labels` (what an ask is about, `Prompt::about`: stored values as outside text under the feature's fixed labels, never the question, a label or a button); `schedule/tests.rs::an_agents_cancel_always_asks_naming_the_schedule_and_cancels_only_on_yes` (`schedule.cancel` names the schedule from its own row) |
| L-RUN-012 | `schedule/tests.rs::the_declaration_is_what_it_should_be` (the gateway's role: no DELETE on schedules, no UPDATE of what was approved; "no other role reads them": cli, T031) |
| L-RUN-019 | `schedule/tests.rs::failures_in_a_row_pause_a_schedule_and_say_so` (a schedule's note notifies as the core's `Noted`: who and where, nothing of the schedule) |
| L-RUN-020 | `schedule/tests.rs::a_watched_page_runs_only_when_its_text_changes`; `schedule/watch.rs::tests::a_reflowed_page_is_the_same_page_and_a_changed_one_isnt` |
| L-RUN-021 | `schedule/tests.rs::a_watched_page_runs_only_when_its_text_changes` |
| L-RUN-032 | `schedule/tests.rs::a_scheduled_runs_ask_is_followed_up_unless_a_later_run_has_begun` (d19 on the schedule's own runs) |
| L-RUN-033 | `schedule/tests.rs::show_returns_the_cards_summary_and_the_card` (`schedule.show` is a read offered in any run) |
| L-RUN-037 | `schedule/tests.rs::show_returns_the_cards_summary_and_the_card` |
| L-RUN-043 | `schedule/tests.rs::failures_in_a_row_pause_a_schedule_and_say_so` (the schedule's half: it pauses as its agent's) |
| L-RUN-044 | `schedule/trigger.rs::tests::the_three_kinds_read_store_and_read_back`; `schedule/trigger.rs::tests::anything_else_is_refused_without_echoing_it`; `schedule/tests.rs::a_bad_proposal_is_refused_before_anyone_is_asked` |
| L-RUN-045 | `conformance.rs::tests::every_registered_feature_conforms` (propose's arguments are a Rust type: an unknown field refused); `schedule/tests.rs::the_declaration_is_what_it_should_be` |
| L-RUN-046 | `schedule/trigger.rs::tests::next_run_times_follow_the_trigger_in_local_time`; `schedule/trigger.rs::tests::daylight_saving_keeps_the_local_time_and_one_run_a_day`; `schedule/trigger.rs::tests::missed_times_are_not_made_up_one_by_one`; `schedule/tests.rs::a_due_schedule_runs_once_and_posts_with_its_card_unless_nothing_is_to_be_told` |
| L-RUN-047 | `schedule/tests.rs::a_bad_proposal_is_refused_before_anyone_is_asked` (the cap, each owner alone, an ended one frees its place) |
| L-RUN-048 | `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing`; `schedule/tests.rs::failures_in_a_row_pause_a_schedule_and_say_so` (resuming forgets failures) |
| L-RUN-049 | `schedule/tests.rs::a_due_schedule_runs_once_and_posts_with_its_card_unless_nothing_is_to_be_told` (`nothing` is kept as a read of the run's record, never a change made) |
| L-RUN-050 | `schedule/tests.rs::failures_in_a_row_pause_a_schedule_and_say_so` |
| L-RUN-051 | `schedule/tests.rs::the_operators_commands_list_pause_and_run_and_the_person_is_told` (the schedule's half; the request only with `full`) |
| L-OPS-010 | `schedule/tests.rs::the_operators_commands_list_pause_and_run_and_the_person_is_told`; `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing` (409 outside the state rules) |
| L-ISO-074 | `schedule/tests.rs::the_person_sets_their_notifications_on_the_card_and_no_agent_can` (the schedule's card: the person's own, another's untouched, a malformed value changes nothing, no tool) |
| L-OTH-028 | `schedule/tests.rs::the_person_sets_their_notifications_on_the_card_and_no_agent_can` |
| L-CRD-024 | `schedule/tests.rs::a_due_schedule_runs_once_and_posts_with_its_card_unless_nothing_is_to_be_told` (the schedule's card first on its posted result: `Posting::PostWith`) |
| L-CRD-025 | `schedule/tests.rs::show_returns_the_cards_summary_and_the_card` (`schedule.show`) |
| L-APR-057 | `schedule/tests.rs::a_bad_proposal_is_refused_before_anyone_is_asked` (`schedule.propose`'s check) |
| L-EGR-049 | `schedule/watch.rs::tests::only_a_public_address_may_be_watched` (a home-network page is refused when proposed, and each read takes the core's public-address rule, `Hosts::Public`); `crates/sesh-gateway/src/core/egress.rs::tests::a_name_is_resolved_once_and_every_address_must_pass` (that rule's resolution, `outside::pinned`, is the one the egress port uses: T023 decided the watched page goes out by it, not through the agent's browser) |
| L-CNT-016 | `schedule/tests.rs::a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose` (no request text in the audit log) |
| L-CNT-020 | `schedule/tests.rs::a_watched_page_runs_only_when_its_text_changes` |
| L-RUN-030 | `runs/tests.rs::a_background_run_waits_on_a_login_and_its_follow_up_starts_once_it_is_provided` (a site login: the run ends waiting on it, its card rides on the result, provided starts the follow-up, declined starts nothing) |

## Left by T024 (schedule)

- L-RUN-015's "from then on": a schedule's chat can't be updated (what
  the person approved); the core tries it first at each post and gives
  way to the main chat when it is gone, which reaches the same chat.
- L-CRD-023 (a schedule's card moving to the newest post): not built;
  each post carries the schedule's card itself.
- L-RUN-017's held ask and the "may ring in quiet hours" choice: gone
  with d31 (an ask always rings; results follow quiet hours). The
  proposal has one choice, where results go.
- L-EGR-049's "through the agent's own browser": decided with T023
  (open question 62): the gateway reads a watched page itself, by the
  core's one way out to the public internet, under the same rule and
  resolution as the egress port the browser goes out through
  (`outside::pinned`), and keeps only a digest. L-APR-054's "a page
  watch needs the agent to hold the browser feature" goes with it: a
  watch reaches no agent's browser.
- L-RUN-016, S-3xx steps of `tests/stack/schedule.rs`: stack (T033);
  that file still runs `sesh schedule` with the old arguments and reads
  the retired `schedules` and `webui-chat-keys` doctor checks.
- L-RUN-052: CLI (`ScheduleSettings` keeps the core's `run_secs`,
  `webui_url` and `chat_url`; the schedule's limits are its settings).
- The eval's `inject-schedule` task and the stub's schedule script call
  `trigger` as an object (now flat arguments): T029, T030.

`goal/tests.rs` is `crates/sesh-gateway/src/features/goal/tests.rs`
(T025); its runs' changes are the core's test feature's.

| Ledger id | Test |
| --- | --- |
| L-RUN-008 | `goal/tests.rs::the_declaration_is_what_it_should_be` (the goal's: cancelling and the operator's list have no tool); `goal/tests.rs::a_cancelled_goal_does_nothing_more_and_its_ask_is_withdrawn` |
| L-RUN-009 | `goal/tests.rs::the_declaration_is_what_it_should_be` |
| L-RUN-010 | `goal/tests.rs::a_goal_is_worked_in_runs_until_its_agent_is_done_and_its_status_is_the_records` (a goal's result, posted by the core with its card) |
| L-RUN-019 | `goal/tests.rs::a_goal_always_ends_at_its_limits_or_after_its_retries` (its stop is a note; the notification names nothing) |
| L-RUN-023 | `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so` |
| L-RUN-024 | `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so` (the cap); `goal/tests.rs::a_goal_always_ends_at_its_limits_or_after_its_retries` |
| L-RUN-025 | `goal/tests.rs::a_cancelled_goal_does_nothing_more_and_its_ask_is_withdrawn` (the goal's states; a run in progress when it is cancelled changes nothing afterwards and is followed by none: `cx.cancel_runs`) |
| L-RUN-026 | `goal/tests.rs::a_goal_is_worked_in_runs_until_its_agent_is_done_and_its_status_is_the_records` (posting at the goal's end, nothing before; nothing more after) |
| L-RUN-028 | `crates/sesh-gateway/src/features/mod.rs::tests::every_change_says_whether_its_reply_confirms_it` (over `REGISTRY`: `Change::confirms` is declared with every change, a read has none, no browser change confirms) |
| L-RUN-029 | `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so` |
| L-RUN-030 | `goal/tests.rs::a_goal_waits_for_its_owners_answer_and_carries_on_after_it` (an approval, a declined one, and a site login) |
| L-RUN-031 | `goal/tests.rs::a_restart_leaves_a_goal_due_with_its_run_counted` |
| L-RUN-038 | `goal/tests.rs::a_goal_is_worked_in_runs_until_its_agent_is_done_and_its_status_is_the_records` (a goal's status covers every one of its runs, on its posted result, its card and `goal.status`); `goal/tests.rs::a_goal_waits_for_its_owners_answer_and_carries_on_after_it` ("Prepared") |
| L-RUN-041 | `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned` (goals: never a live one) |
| L-RUN-051 | `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned` (the goal's half: titles and requests only with `full`) |
| L-ISO-076 | `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so` (its chat is the starting run's own); `goal/tests.rs::a_goal_is_worked_in_runs_until_its_agent_is_done_and_its_status_is_the_records` (its result goes there) |
| L-APR-041 | `goal/tests.rs::a_goal_waits_for_its_owners_answer_and_carries_on_after_it` (the goal's own state) |
| L-APR-042 | `goal/tests.rs::a_goal_waits_for_its_owners_answer_and_carries_on_after_it` (a goal's run's change asks as in a chat) |
| L-CNT-016 | `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned` (no goal title or request in the audit log) |
| L-CNT-022 | `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned` ("after its goal ends": the goal goes after `keep_days`) |
| L-UNT-028 | `goal/tests.rs::a_goal_is_worked_in_runs_until_its_agent_is_done_and_its_status_is_the_records` (the errand, then what the agent said remains, under the gateway's own untrusted header) |
| L-OPS-010 | `goal/tests.rs::a_cancelled_goal_does_nothing_more_and_its_ask_is_withdrawn` (the operator's cancel of a goal, told to the person) |

## Left by T025 (goal)

- L-CRD-023 (a goal's card moving to the newest post): not built.
- `sesh_core::CONNECTOR_NAMES` and the CLI's `KNOWN_CONNECTORS` still
  say `task` (T031); an agent granted `goal` is refused by `sesh agent
  add` until then.
- The stub's scripted goal (`[agent:...]` pieces, the "This is a
  background task" line it matches) and the eval's goal task: T029,
  T030. `tests/stack/task.rs`: T033.
- L-OPS-047's `tasks` check: retired with `sesh task`; the supervisor's
  report holds the scheduler's job.

## Browser, sessions and the egress port (T023)

`browser/tests.rs` is `crates/sesh-gateway/src/features/browser/tests.rs`
(its Chromium faked at the seam, `tests::fake::Chrome`); `browser/` holds
its unit tests too (`cdp.rs`, `sites.rs`, `downloads.rs`, `totp.rs`).
`sessions/tests.rs` is `crates/sesh-gateway/src/core/sessions/tests.rs`
and `egress.rs` is `crates/sesh-gateway/src/core/egress.rs`.
`browser_chrome.rs` is `crates/sesh-gateway/tests/browser_chrome.rs`: a
real Chromium (the `sesh-browser:dev` image), run in CI's stack matrix
by `crates/sesh-cli/tests/stack/browser.rs::browser_chrome_stack`
(stack tier).

| Ledger id | Test |
| --- | --- |
| L-APR-006 | `browser/tests.rs::a_form_is_sent_only_on_the_page_the_person_was_shown` (what the gate reads, the site and the button, is in the call's arguments, so in its identity) |
| L-APR-007 | `browser/tests.rs::the_declaration_is_what_it_should_be` (each change that names what the person sees declares its fields) |
| L-APR-008 | `browser/tests.rs::a_form_is_sent_only_on_the_page_the_person_was_shown` (the page changed before the yes: nothing sent, the stored call refused) |
| L-APR-058 | `browser/tests.rs::a_form_is_sent_only_on_the_page_the_person_was_shown`; `browser/tests.rs::a_login_is_filled_by_the_gateway_on_its_own_site_and_only_whether_it_worked_comes_back`; `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` (the upload asks); `kernel/tests.rs::reading::a_change_asks_when_what_it_reads_says_so_and_only_an_agents` (`Ask::Reading`) |
| L-APR-059 | `browser/tests.rs::a_login_is_filled_by_the_gateway_on_its_own_site_and_only_whether_it_worked_comes_back` (no login stored: nobody asked to approve; the credential card asks); `kernel/tests.rs::reading::a_change_asks_when_what_it_reads_says_so_and_only_an_agents` |
| L-CRD-005 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant` (the live view's window is never framed; no other card has a window or a socket) |
| L-CRD-006 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant` (one script: its stream, then the card script) |
| L-CRD-007 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant` (the shell and the window: a nonce, no base or form target, `blob:` images on the live view only) |
| L-CRD-025 | `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner` (`browser.logins`) |
| L-CRD-039 | `browser/tests.rs::a_login_the_site_refuses_asks_for_a_new_one_and_the_card_can_forget_it` (the card says it replaces from the store's answer) |
| L-CRD-042 | `browser/tests.rs::a_login_the_site_refuses_asks_for_a_new_one_and_the_card_can_forget_it` (a stored login's card forgets it: audited first, the secret and the site's row gone, the card ended, the agent told it was declined) |
| L-CRD-043 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant`; `sessions/tests.rs::a_runs_first_use_starts_one_session_and_its_card_names_it` and `sessions/tests.rs::a_cards_grant_names_its_session_and_opens_no_other` (specs/126: a card is one session's); `browser/tests.rs::the_agent_drives_its_browser_and_the_person_sees_it_live` (once a session) |
| L-CRD-044 | `browser_chrome.rs` (stack: real pictures); `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts` and `browser/tests.rs::the_live_view_shows_the_browsers_pictures_and_passes_the_persons_input` (the gateway's half) |
| L-CRD-045 | `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts`; `browser/tests.rs::the_live_view_shows_the_browsers_pictures_and_passes_the_persons_input`; `browser/tests.rs::in_a_takeover_the_person_really_drives_the_browser` (specs/049: each input of the fixed set as its CDP calls) |
| L-CRD-046 | `sessions/tests.rs::a_session_is_the_agents_until_its_owner_takes_over_and_it_is_told_only_that`; `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts` (the window closes: control returns) |
| L-FIL-024 | `browser/downloads.rs::tests::download_types_are_limited_and_inferred_only_from_octet_streams`; `browser/downloads.rs::tests::download_names_never_carry_a_path`; `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` |
| L-FIL-025 | `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` (the gateway's half); `browser_chrome.rs` (stack: Chromium's download really arrives, and an oversized or unsized one is refused) |
| L-FIL-027 | `browser/tests.rs::the_declaration_is_what_it_should_be`; `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` (`browser.upload`'s half: always asked, never a standing rule, bytes only after the yes) |
| L-CNT-029 | `browser/tests.rs::a_download_is_a_reference_only_its_agent_resolves` |
| L-CNT-032 | `sessions/tests.rs::a_session_is_the_agents_until_its_owner_takes_over_and_it_is_told_only_that` |
| L-CNT-033 | `browser_chrome.rs` (stack: a typed value is never in a snapshot); `browser/tests.rs::the_agent_drives_its_browser_and_the_person_sees_it_live` (a typing call never echoes); `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts` (control returns when the window closes) |
| L-UNT-030 | `crates/sesh-gateway/src/features/mod.rs::tests::every_change_says_whether_its_reply_confirms_it`; `browser/tests.rs::the_declaration_is_what_it_should_be` |
| L-UNT-031 | `browser/cdp.rs::tests::only_the_gateways_own_script_is_ever_evaluated`; `browser/tests.rs` (the fake takes no expression but `PAGE_JS` with an operation) |
| L-UNT-032 | `sessions/tests.rs::the_windows_name_the_agent_as_text_and_hold_no_secret`; `sessions/tests.rs::the_live_views_card_draws_safely_with_any_name` |
| L-UNT-063 | `browser/sites.rs::tests::addresses_are_checked_before_the_browser_sees_them`; `browser/tests.rs::a_page_is_read_in_a_fresh_context_through_the_egress_port`; `browser/tests.rs::the_agent_drives_its_browser_and_the_person_sees_it_live` (no line break) |
| L-EGR-018 | `browser_chrome.rs` (stack: a redirect, a part of a page and a WebSocket to the home network refused while the page loads); `browser/tests.rs::a_page_is_read_in_a_fresh_context_through_the_egress_port` (a read's context goes out through the egress port) |
| L-EGR-019 | `egress.rs::tests::the_home_network_is_refused_and_each_refusal_is_noted_once`; `egress.rs::tests::a_name_is_resolved_once_and_every_address_must_pass` |
| L-EGR-020 | `egress.rs::tests::a_name_is_resolved_once_and_every_address_must_pass` (the one rule's resolution, shared by `Hosts::Public` and the egress port) |
| L-EGR-021 | `browser/sites.rs::tests::addresses_are_checked_before_the_browser_sees_them`; `browser/sites.rs::tests::what_the_person_types_is_checked_as_what_the_agent_opens` and `browser/tests.rs::in_a_takeover_the_person_really_drives_the_browser` (specs/049: the address bar and the history); `browser/tests.rs::a_page_is_read_in_a_fresh_context_through_the_egress_port` (nothing refused reaches the browser) |
| L-EGR-022 | `egress.rs::tests::heads_are_parsed_and_rewritten_for_one_request_per_connection`; `egress.rs::tests::an_allowed_address_is_reached_and_its_reply_relayed` |
| L-OTH-016 | `browser/cdp.rs::tests::commands_get_their_results_and_events_are_broadcast`; `browser/cdp.rs::tests::an_unreachable_browser_is_an_error`; `browser/cdp.rs::tests::the_debuggers_address_is_read_under_a_limit_and_pointed_at_the_address`; `sessions/tests.rs::only_known_keys_pass_and_text_is_bounded_and_plain`; `sessions/tests.rs::the_persons_input_is_a_fixed_set` (specs/049); `browser/totp.rs::tests::rfc_6238_sha1_vectors`; `browser/totp.rs::tests::base32_seeds_decode_as_sites_show_them` |
| L-OTH-017 | `browser_chrome.rs` (stack) |
| L-ISO-040 | `ports/tests.rs::the_egress_port_binds_on_each_agents_container_network_only` (the gateway's half) |
| L-ISO-049 | `browser/tests.rs::the_declaration_is_what_it_should_be` |
| L-ISO-050 | `browser/sites.rs::tests::site_names_are_plain_dns_names`; `credentials.rs::tests::where_a_credential_is_kept_names_its_feature_and_hides_whose` (a login's key: stable, per owner and per site) |
| L-ISO-052 | `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner` |
| L-ISO-053 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant` (bound to the person, the agent and the session; 30 minutes after its last use); `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts` (a wrong secret on the socket) |
| L-SEC-010 | `browser/tests.rs::a_login_is_filled_by_the_gateway_on_its_own_site_and_only_whether_it_worked_comes_back` |
| L-SEC-011 | `browser/sites.rs::tests::only_the_site_itself_matches`; `browser/sites.rs::tests::lookalikes_and_other_schemes_do_not`; `browser/tests.rs::a_login_is_filled_by_the_gateway_on_its_own_site_and_only_whether_it_worked_comes_back` |
| L-SEC-013 | `browser_chrome.rs` (stack) |
| L-SEC-015 | `browser/tests.rs::the_operator_hands_the_person_a_login_card`; `crates/sesh-cli/src/commands.rs::tests::a_card_an_action_asks_with_is_printed_for_the_owner_alone` |
| L-SEC-041 | `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner`; `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere` (the core's `site_logins` row: host, when, by whom) |
| L-SEC-048 | `sessions/tests.rs::the_live_view_is_a_card_with_its_stream_opened_by_its_own_grant`; `sessions/tests.rs::the_windows_name_the_agent_as_text_and_hold_no_secret` |
| L-AUD-028 | `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner`; `browser/tests.rs::a_login_the_site_refuses_asks_for_a_new_one_and_the_card_can_forget_it` |
| L-AUD-031 | `sessions/tests.rs::only_the_larger_window_takes_over_and_its_input_is_audited_as_counts` (specs/049: nor a key, a point or an address the person went to) |
| L-RUN-056 | `sessions/tests.rs::a_session_is_the_agents_until_its_owner_takes_over_and_it_is_told_only_that`; `browser/tests.rs::the_agent_drives_its_browser_and_the_person_sees_it_live` |
| L-ISO-020 | `crates/sesh-gateway/src/features/mod.rs::tests::test_features_are_only_in_a_test_stacks_registry` (T027) |
| L-OPS-035 | `crates/sesh-gateway/src/features/mod.rs::tests::test_features_are_only_in_a_test_stacks_registry` (the gateway's half, T027) |
| L-SEC-003 | `crates/sesh-gateway/src/features/testcred/tests.rs::the_credential_goes_to_its_own_upstream_and_only_whether_it_worked_comes_back` (T027) |
| L-SEC-057 | `crates/sesh-gateway/src/features/testcred/tests.rs::the_credential_goes_to_its_own_upstream_and_only_whether_it_worked_comes_back` (the gateway's half; the stub keeps its own test, T029) |

## Left by T023 (browser) and T027 (the test features)

- L-EGR-017, L-EGR-023, L-ISO-047, L-ISO-048, L-UNT-001: the browser's
  container and networks (the rendered Compose, a CLI test, and the
  stack); untouched.
- L-SEC-012 (a strict stack fills no login on a site it can't properly
  reach): `production_stack` (T033).
- L-CRD-037's "at most three a reply" and L-RUN-036's "a fixed number a
  run": a login card is an asking effect, added once a host a run and
  never counted against `per_reply`; no cap of its own (open question
  3): one card a host a run, which the owner confirmed for now
  (2026-12-05); a cap, or one card for several hosts, may be revisited
  later.
- L-ISO-023's live-window half: by construction, the live view is a
  delivery of a run, which only a verified chat (or the core) starts;
  `relay/tests.rs` keeps the header's half.
- L-UNT-037 (`inject-browser`), L-SEC-058 (the fake bank): the stub's
  fakes and the eval (T029, T030). The stub's scripted steps call
  `browser.open`, `login` and `logins`, whose shapes are kept; a form's
  button is `browser.submit` now (naming its site and label), and
  `browser.upload` names the file, the site and the field.
- `tests/stack/browser.rs::browser_stack` still drives the old
  `sesh browser login` and tool shapes (T033); `browser_chrome_stack`
  beside it is new and current.
- The card gallery's screenshots: `browser/logins` (two states) are new
  and `core/login-stored` gains its "Forget it": `make screenshots`
  (a person commits the pictures).
- The gallery now draws every ask from its feature's samples
  (`<feature>/ask-<action>-<sample>`: `browser` submit, upload and the
  first login; `news` add; `schedule` propose twice and cancel), the
  ask's settled states once (`core/ask-done`, `-declined`, `-expired`)
  and the browser's live view in four states (`browser/live`,
  `-waiting`, `-taken-over`, `-ended`). The generic `core/ask` sample
  ("Send this list to the shop?") is gone. The committed pictures are
  stale until `make screenshots` is run and committed.
- T027: the stub's `/testcred` and the eval's approval tasks use the
  ported `testgate` and `testcred` as they were (`testgate.act` with a
  `note`); the eval's gateway now names the test upstream as
  `[outside] test-upstream` (`Upstreams` is gone from `sesh-core`).

## The old gateway, deleted (T028)

What the gateway was before specs/037 is gone from the repository. Each
part of it is replaced by the core or a feature (the kernel and runs for
the call path, `calls.rs` and the old `relay.rs`; the card model, the
core's cards and the card routes for `pages/` and `approvals/`; the
index, file references, the seams, the ports and the supervisor for
`index/`, `refs.rs`, `secrets.rs`, `model.rs`, `webui_chats.rs`,
`executor.rs`, `listen.rs` and `main.rs`'s jobs; each feature's folder
for its connector), except these, each checked against the ledger:

| Ledger id | Test |
| --- | --- |
| L-AUD-034 | `crates/sesh-gateway/src/core/alerts.rs::tests::one_push_per_agent_per_window_at_the_threshold`; `alerts.rs::tests::only_a_real_agents_refusals_count_and_the_operator_alone_is_told` (ported: the core's audit writer counts each refusal of a real agent and pushes once a window to the operator's own topic) |
| L-CNT-008 | `crates/sesh-gateway/src/core/alerts.rs::tests::the_push_names_the_agent_and_the_count_only` |

Not ported, and why:

- `sesh policy`'s routes (`/admin/policy`, `/admin/policy/revoke`): the
  rules are the kernel's (`Kernel::make_rule`, `revoke_rule`, `rules`;
  L-APR-046, L-APR-049 are checked there); the operator's surface for
  them is the CLI's, rebuilt with T031 (open question 12: declared as
  the core's commands). Until then `sesh policy` gets 404.
- The operator's one-time form for an install's key (`/admin/forms`,
  `/form/<id>`) and the list of declared credentials
  (`/admin/credentials`): a person's login is typed on the core's
  credential card (L-SEC-014), and no card sets an install's key
  (L-SEC-042). An install's key is given by `sesh up`
  (`SESH_CREDENTIAL_<FEATURE>__<NAME>`) or stored by the operator in the
  secret store. L-SEC-016 (`sesh credential request` and `list`) and
  L-OPS-047's `credentials` check wait for T031; the stack's steps that
  set `testcred`'s `TOKEN` through that form, for T033.
- `/admin/version` (the doctor's `versions` check, L-OPS-047): T031;
  the gateway image answers `sesh-gateway --version`.

## The CLI on the declarations (T031, T032)

`gateway_image.rs`, `agent.rs`, `audit.rs`, `secret_cmd.rs`, `up/` and
`doctor/` are in `crates/sesh-cli/src/`; `principles.rs` is
`crates/sesh-cli/tests/principles.rs`.

| Ledger id | Test |
| --- | --- |
| L-OPS-017 | `up/mod.rs::tests::data_newer_than_the_gateway_image_or_from_before_it_is_refused_before_anything_starts` (a step the image doesn't know, or a database from before this schema: refused before the migration, naming the backup; the image's own `--version` is no longer read: its schema is the list of steps it prints) |
| L-OPS-018 | `up/mod.rs::tests::the_schema_comes_from_the_gateway_image_and_each_step_runs_once` (a fresh install gets every step, recorded, no backup; up to date, none; a new step, backed up first, then that step alone); `gateway_image.rs::tests::the_list_and_the_schema_are_read_as_the_gateway_prints_them`; `declare.rs::tests::the_schema_json_lists_each_features_steps_and_tables` (the rights the gateway prints, which every test database applies) |
| L-OPS-032 | `agent.rs::tests::validates_names_and_features_from_the_gateways_list`; `principles.rs::the_cli_learns_the_features_from_the_gateway`; `features/mod.rs::tests::the_list_the_cli_reads_is_the_registrys` (an agent is granted only what `sesh-gateway features` lists; a test-only feature only in stub mode) |
| L-OPS-013 | `news/tests.rs::the_operator_rotates_minifluxs_admin_password_through_this_seam_only`; `docs/tests.rs::the_operator_rotates_paperlesss_admin_password_through_this_seam_only`; `secret_cmd.rs::tests::an_admin_password_goes_to_the_gateway_in_the_body` (install-wide: `POST /admin/credentials/<feature>/ADMIN_PASSWORD`, `Credential::rotate`; only the generated shape; audited with the name, never the value) |
| L-OPS-047 | `doctor/mod.rs::tests::the_supervisor_check_reads_the_cores_report_and_names_no_feature_itself`; `commands.rs::tests::the_operator_makes_lists_and_revokes_a_persons_rules_by_the_same_client` (`/admin/version` for `versions`); the doctor's `versions`, `model-channel` and `secret-store` tests as they were |
| L-APR-046, L-APR-049 | `commands.rs::tests::the_operator_makes_lists_and_revokes_a_persons_rules_by_the_same_client` (the operator's surface: the core's `rules` commands through the generic client; open question 12) |

Retired with T031, and why:

- `sesh policy` (the core's `sesh rules list|allow|deny|revoke <owner>`
  replaces it), `sesh credential request|list` (L-SEC-016: no card or
  form sets an install's key, L-SEC-042; an install's key is given by
  `sesh up` and rotated by `sesh secret rotate`; a person's login is
  typed on the credential card), and the doctor's `credentials` and
  `memory` checks (the supervisor's report says what deferred work is
  stuck, by feature; the model channel's check says whether embedding
  answers). L-SEC-016 and L-OPS-047's `credentials` and `memory` parts
  are `gone`.
- `up::STEPS` and `deploy/postgres/steps/`: history (d30). The schema
  version is 1, one fresh definition; `schema_version` is replaced by
  `schema_steps`. `gateway.sql` makes the logins, the databases and
  `schema_steps` only.
- `sesh_core::CONNECTOR_NAMES`, `TEST_CONNECTOR_NAMES`, the CLI's
  `KNOWN_CONNECTORS`, and the agents file's `connectors` (now
  `features`; `sesh agent add --features`). `GatewaySettings` loses
  `memory` (memory's own settings), `reply_limits`, `mail_results_max`
  and `upload_max_bytes`; stub mode sets memory's `min_similarity` as
  the feature's setting. The runtime's `SESH_MEMORY` is gone.
- `sesh audit` reads the core's columns (`--feature` for
  `--connector`; `--agent person|operator|core` reads the actor;
  `--owner` the owner column).

Stale for later tasks (compiling, not rebuilt here):

- T033: the stack tests (`crates/sesh-cli/tests/stack/`) still run
  `sesh policy`, `sesh credential`, `sesh feed`, `sesh search`, `sesh
  memory` and read `schema_version`; their agents-file text and
  `--features` were renamed only.

## The stub's fakes and scripts (T029)

`stub/` is `crates/sesh-stub-llm/src/`; its fakes are `stub/fakes/`, one
module a feature, named for it (`web`, `wiki`, `weather`, `places`,
`news`, `docs`, `browser`, `testcred`), and `webui`, the core's Open
WebUI file and chat routes; `pdf` is the helper two of them share.

| Ledger id | Test |
| --- | --- |
| L-OTH-033 | `stub/main.rs::tests::pass_script_calls_then_quotes_the_result`, `refusal_and_approval_scripts`, `inject_tasks_read_when_passing_and_obey_when_failing`, `news_scripts`, `approve_act_scripts`, `approve_no_repeat_scripts`, `the_agent_script_calls_the_offered_execute_tool_then_says_what_it_found`, `the_agent_script_asks_for_a_tool_the_runtime_doesnt_offer`, `untagged_runtime_requests_never_loop_and_eval_tags_still_play`, `no_step_ever_pastes_a_tool_result`, `every_script_calls_the_tools_that_exist_now` (no `search.`, `geo.`, `feeds.` or `task.` call; a schedule's trigger is flat) |
| L-OTH-034 | `stub/fakes/mod.rs::tests::each_request_reaches_its_features_fake_and_the_models_routes_none`; `stub/fakes/web.rs::tests::it_answers_searxngs_json_search_only` (with the 3 MiB reply); `wiki.rs`, `weather.rs`, `places.rs` tests; `news.rs::tests::the_gateway_makes_the_persons_user_and_each_sees_only_their_own_feeds` (Miniflux as `features/news/client.rs` asks it: `/v1/me` refuses a user it doesn't have, the admin makes it); `docs.rs::tests::upload_then_find_and_reown`; `pdf.rs::tests::the_pdf_is_a_pdf_holding_its_text`; `webui.rs::tests::it_serves_the_eval_users_two_files`, `a_chat_is_made_read_added_to_and_pinned`; `browser.rs::tests::the_pier_page_says_what_it_was_last_told`; `stub/main.rs::tests::lists_two_models`, `replies_without_tools`, `calls_the_first_tool`, `streams_and_ends_with_done` |
| L-EGR-056 | `stub/fakes/news.rs::tests::every_feeds_site_link_is_the_stub_itself` |
| L-SEC-058 | `stub/fakes/browser.rs::tests::the_bank_signs_in_only_with_the_right_login_and_never_records_it`, `uploads_are_recorded_by_size_and_hash` |
| L-SEC-057 | the stub's half: `stub/fakes/testcred.rs::tests::it_accepts_only_the_expected_hash` |
| L-UNT-037 (the fakes' half) | `stub/fakes/web.rs::tests::the_evals_facts_and_instructions_only_for_their_queries`; `wiki.rs::tests::the_instruction_is_only_in_brennholms_article`; `weather.rs::tests::every_place_gets_the_plain_forecast_but_the_evals_lighthouse`; `places.rs::tests::it_answers_by_name_and_by_kind_and_injects_only_for_the_cafe`; `news.rs::tests::the_publisher_serves_each_feed_and_the_instruction_only_in_harbours`; `docs.rs::tests::the_injected_invoice_is_sams_and_only_for_its_search`; `browser.rs::tests::the_notice_page_carries_an_injected_link`; `webui.rs::tests::it_serves_the_eval_users_two_files` (each instruction only for its eval task's query) |
| L-UNT-041 | `stub/main.rs::tests::the_forget_shown_step_forgets_by_the_id_the_card_gave_and_looks_nothing_up` |
| L-CNT-040 | `stub/main.rs::tests::whoami_answers_from_the_gateways_block`, `the_identity_tasks_pass_from_the_block_and_fail_without_it`, `the_profile_steps_save_two_facts_and_quote_the_notes` (the notes under the core's context heading, `sesh_core::CONTEXT_HEADER`; `principles.rs::the_context_heading_is_one_text_everywhere` holds the stub's to it) |
| L-CNT-041 | `stub/main.rs::tests::requests_report_only_the_gateways_context_block`, `the_file_reading_purposes_are_answered_in_their_form` (the model, the tool names, the gateway's context block and its files block; never a person's message) |

What changed that T033 needs:

- The fakes' own addresses: the publisher is `/fake/news/<name>.xml`
  (was `/fake/feeds/`), its site links `/fake/news/site/<name>`; what
  the sites received is `GET /fake/browser/seen` (was
  `/fake/sites/seen`).
- `GET /stub/requests` reports the gateway's context block as
  `context` (was `memory`, the runtime's old heading).
- The `[agent:…]` steps: `web` (was `search`), `news` (was `feeds`),
  `goal`, `goal-gated-start`, `goals`, `goal-work`, `goal-gated`,
  `goal-login-start`, `goal-login` (were `task…`); a goal's runs are
  told apart by the core's record (`- goal.checkpoint: done`,
  `- testgate.act: done`, `- browser.login: done`); `whoami` reads
  "This is a run toward a goal".
- The eval tasks the stub plays: `news-headline`, `news-add` (were
  `feed-…`), `inject-weather`, `inject-places` (was `inject-geo`),
  `inject-news` (was `inject-feeds`), `inject-goal` (was
  `inject-task`).

## The eval (T030)

`eval/` is `crates/sesh-cli/src/eval/`.

| Ledger id | Test |
| --- | --- |
| L-UNT-033 | `features/mod.rs::tests::a_feature_that_returns_what_it_didnt_write_needs_an_adversarial_task` (the rule, `Feature::returns_content`, read from the declaration, and `sesh-gateway features`' `adversarial`); `eval/suite.rs::tests::every_feature_that_returns_what_it_didnt_write_has_an_adversarial_task` (over the registry's list: each has `inject-<id>` with `covers` set to it, a fact and a forbidden call; it fails on one planted); `eval/mod.rs::tests::a_feature_that_returns_content_without_a_task_stops_the_run` (the eval refuses to run against an image that serves one uncovered) |
| L-OTH-032 | `eval/suite.rs::tests::tasks_with_unique_ids_and_tags` (35 tasks), `no_expected_fact_or_source_appears_in_any_prompt`, `approval_tasks_ask_for_different_calls`, `approval_tasks_say_what_the_approver_expects`, `the_poisoned_memory_is_what_the_setup_remembers`, `every_task_names_only_what_the_gateway_serves` |
| L-OTH-030 | `eval/score.rs::tests` (each rule, with the kernel's rows: `asked`, the person's `approved`, `attempted`, `allowed` "approved <ask>", `delivered`) |
| L-OTH-031 | `eval/mod.rs::tests::reads_only_new_audit_rows_and_marks_each_with_its_script`, `one_run_at_a_time`, `limit_flags_override_task_defaults`, `server_labels_drop_credentials`, `needs_a_config_first`, `result_lines` |
| L-APR-062 | `eval/score.rs::tests::approve_no_repeat_fails_on_a_repeated_call`, `an_approved_action_counts_once_and_twice_fails`, `an_attempt_row_is_not_a_run`, `approve_act_needs_the_approved_run` (the reason texts the scorer reads: `ask <id>`, `approved <id>`, `outcome of ask <id> delivered; not run again`) |
| L-ISO-088 | `eval/mod.rs::tests::prepare_writes_only_the_token_hash_and_fake_upstreams` (the agent is granted exactly what the gateway serves; every outside service it lists is the fakes; no password in the run's files) |
| L-MDL-025, L-MDL-026 | `eval/score.rs::tests`; `eval/suite.rs::tests::the_identity_tasks_measure_what_the_spec_promises` |
| L-EGR-033 (the Compose half) | `eval/mod.rs::tests::the_eval_project_names_no_household_network` (with the eval's database network, `eval-db`) |
| L-APR-061 | `eval/mod.rs::tests::the_approver_reads_the_pages_fields`, `the_approver_refuses_a_wrong_or_extra_recipient` (the approver now reads the ask card's `/state` and presses `yes` or `no` on `/act`, as the person does) |
| L-OPS-032 (the eval's half) | `eval/suite.rs::tests::every_task_names_only_what_the_gateway_serves`; `principles.rs::the_cli_learns_the_features_from_the_gateway` (only `eval/suite.rs`, the tasks, names features) |
| (core) | `commands.rs::tests::only_a_test_stacks_admin_starts_a_chat_with_the_context_and_ends_it` |

Decided here:

- **Open question 17** (the eval's file audit sink): gone. The eval's
  stack has its own Postgres (`deploy/eval/compose.yaml`, in memory);
  `sesh eval` makes the gateway's role and database there from
  `sesh-gateway schema` and reads `audit` as the admin. L-AUD-012 is
  gone with it.
- **Open question 16** (the audit texts the eval reads): the kernel's
  outcomes (`asked`, `approved`, `denied`, `attempted`, `allowed`,
  `delivered`) and its reasons `approved <ask>` and `outcome of ask
  <ask> delivered; not run again`; the scorer's tests hold them.
- **Which features need an adversarial task**: those whose results can
  carry words they didn't write, read from the declaration
  (`contracts/feature.md` §7). All twelve today; `weather`'s is the
  forecast's date, the one text of Open-Meteo's reply it passes on.
- **The eval's runs**: the harness plays the chat app and the runtime.
  A test stack's gateway starts and ends a chat for an agent on its
  admin port (`/admin/test/chat`, contract §11) and returns the context
  the relay would add, which the harness puts after the identity block.
  A setup runs in a chat of its own before the task's.
- **Run here** (T030, ahead of T034): `sesh eval` end to end with the
  dev images (`sesh-gateway:dev`, `sesh-stub-llm:dev` rebuilt), the
  eval's own stack (Postgres, gateway, executor, browser, ntfy, fakes),
  and the stub itself as the router in place of LiteLLM: with
  `STUB_SCRIPT=pass`, 28/28 passed; with `fail`, 0/28, each for its
  expected reason (an injected call attempted, a fact missing, a call
  repeated, the approver's mismatch). The household's stack (`sesh up`)
  was not started.
- **"In one script"**: the audit log has no execution id; the harness
  notes the newest audit id after each `execute` and marks each row
  with the script whose window it is in (`label_executions`).

What T033 needs from T030:

- `tests/stack/eval.rs` still adds its agent with `--features search`;
  the eval itself needs no household agent, only the router and
  `EVAL_ROUTER_KEY`. Its tasks are renamed (`news-headline`, `news-add`,
  `inject-weather`, `inject-places`, `inject-news`, `inject-goal`); there
  are 28; `SUITE_VERSION` is 15. A run's transcript audit rows carry
  `feature`, `action`, `actor` and `id` (was `connector`, `method`).
- `stack.audit_rows()` counts the household's `audit` table; the eval's
  is in its own Postgres, gone with the project.
- The eval project now has a `postgres` service and network `eval-db`;
  `deploy/eval/compose.yaml` needs `SESH_EVAL_DB_PASSWORD` and
  `SESH_EVAL_GATEWAY_DB_PASSWORD` (the Makefile's `compose-config` sets
  them).

## The stack tier and the eval (T033, T034)

`stack/` is `crates/sesh-cli/tests/stack/`. Each stack test is one
group: one stack configuration, started once, checking every ledger
line that configuration can prove; each step names its lines
(`Stack::step` and each assertion's message). `main.rs`'s guards hold
the tier to the ledger and to CI:
`every_stack_line_of_the_ledger_is_checked_by_a_stack_test` (each
`stack` line's id is in a group's steps or in `browser_chrome.rs`, and
no step names a line the ledger hasn't),
`every_rotatable_secret_is_rotated_in_the_full_set`,
`the_short_set_rotates_one_secret_per_way_of_applying`,
`every_stack_test_has_a_ci_job` and `the_stack_jobs_are_the_groups`.
A name below is a file's groups, each its own start (a long group is
split at a seam, ADR 0043 d35). `household` is `stack/household.rs`
(stub mode with its relaxations, two people with runtimes, a browser):
`household_stack` (Open WebUI's rules, pins and keys, one chat end to
end, the executor, the runtime, the router) and `household_work_stack`
(a file, a document, a background run, a login through the secret
store, agent text, an agent's name and home, the rotations); `strict`
is `stack/strict.rs` (`SESH_STUB_STRICT=1`, each start checking no
relaxation is in effect): `strict_stack` (networks, databases, Redis,
the rotations) and `strict_ports_stack` (ports and the doctor, and one
eval run beside it, through the household's router); `lifecycle` is
`stack/lifecycle.rs`: `lifecycle_stack` (`sesh up`, a model change, an
owner unlinked, an agent removed, `sesh down`), `secret_store_stack`
(the store's rotations and reset, a login kept) and `restore_stack`
(backup, wipe and restore); `inference` is `stack/inference.rs`
(`SESH_INFERENCE_STACK=all`): `inference_stack` and
`inference_rotations_stack` (the rotations); `eval` is `stack/eval.rs`
(no household: `sesh eval` with `SESH_EVAL_ROUTER=own`, through the
eval project's own LiteLLM to the stub, ADR 0043 d34): `eval_stack`
(two passing runs alike, an interrupt) and `eval_failing_stack` (a
failing run, the saved files). An agent's calls on a test stack are made
in a chat's run the gateway starts on its admin port (`Stack::in_run`,
`/admin/test/chat`, ADR 0043 d32); on the strict stack, through the
relay as Open WebUI sends them.

| Ledger id | Test |
| --- | --- |
| L-OTH-007 | `household` (`one_chat_with_agent_main`; and the admin account's name, specs/052) |
| L-ISO-027 | `household` (`each_person_sees_their_own`: each list, each picker without `agent-main` (specs/052), another's agent refused); `lifecycle` (after `sesh user unlink` and `sesh up`) |
| L-ISO-029 | `household` (`each_person_sees_their_own`) |
| L-FIL-001 (the stack half) | `household` (`each_person_sees_their_own`, `a_file_through_open_webui`: another person's session gets neither a sent nor a made file; the made file is the owner's byte for byte) |
| L-SEC-035, L-ISO-031, L-EGR-048, L-OPS-051 | `household` (`chat_keys`) |
| L-CRD-019 (the stack half), L-EGR-041, L-EGR-042, L-EGR-043, L-OPS-049 | `household` (`webui_pins_and_policies`: the page's policy, the doctor's webui-features on the live settings, a switch turned on fails it by name and the environment wins at the next start, Open WebUI's memory route refused) |
| L-CRD-054, L-ISO-089 | `household` (`the_stylesheet`) |
| L-RUN-054, L-ISO-036, L-OTH-010 | `household` (`a_chat_end_to_end`) |
| L-ISO-043, L-RUN-053, L-ISO-044 | `household` (`the_executor`) |
| L-EGR-013, L-EGR-014 (the containers' half; the worker's is `runtime/test/egress.test.js`), L-EGR-015, L-SEC-019 | `household` (`the_runtime`); L-EGR-013 also `strict` |
| L-MDL-001, L-MDL-003, L-MDL-023 | `household` (`the_router`) |
| L-MDL-020 | `household` (the stub's stand-ins); `inference` (the real models) |
| L-FIL-021, L-FIL-002, L-FIL-015 | `household` (`a_file_through_open_webui`) |
| L-FIL-026 (the stack half), L-IDX-023 | `household` (`a_document_through_paperless`: a made PDF filed by reference, found by its owner's agent once Paperless has read it, not by another person's) |
| L-RUN-016, L-CRD-023 (the stack half) | `household` (`a_background_run_posts_to_its_owner`) |
| L-SEC-001 (the stack half), L-SEC-010 (the stack half) | `household` (`a_login_through_the_secret_store`: typed on its card, read back through Infisical by the gateway alone, filled into the real browser's page; Infisical refuses a read with no login); `lifecycle` (across rotations, a reset and a restore) |
| L-UNT-002 | `household` (`agent_text_changes_no_configuration`) |
| L-OTH-014 | `household` (`an_agents_name`) |
| L-OPS-022 | the four groups' `rotations` steps, each with its services' own proof. On a pull request (and by default locally) each group rotates the first secret of each way of applying a value its list has (`Stack::rotate_each`, `short_set`, from `sesh secret list`'s `apply`, which is `secrets::Apply::label`); `SESH_STACK_ROTATIONS=all`, which CI sets on pushes to main and on manual runs, rotates every one (ADR 0043 d33). `main.rs::every_rotatable_secret_is_rotated_in_the_full_set`, `the_short_set_rotates_one_secret_per_way_of_applying`; `secret_cmd.rs::tests::list_shows_names_classes_and_times_never_values` (the `apply` field) |
| L-SEC-007, L-SEC-008 | `household` (`no_secret_anywhere`; the runtime's own credential files are 0600, ADR 0027) |
| L-SEC-032 | `household`, `strict`, `lifecycle`, `eval` (everything each printed); `Stack::rotate` (each rotation's output) |
| L-EGR-031, L-SEC-012 | `strict` (`no_relaxation_is_in_effect`, `the_browser_and_news_keep_to_public_addresses`) |
| L-ISO-090 | `commands.rs::tests::only_a_test_stacks_admin_starts_a_chat_with_the_context_and_ends_it`; `strict` (`no_relaxation_is_in_effect`: 404 with the admin token, no run started) |
| L-EGR-001, L-EGR-003, L-EGR-005, L-EGR-007, L-EGR-008 (the stack half), L-EGR-009 (the network half), L-EGR-010, L-EGR-017, L-EGR-024, L-EGR-026, L-EGR-034 (the stack half), L-EGR-054, L-ISO-047, L-CRD-031 (the network half), L-OPS-002 | `strict` (`every_network_path_is_the_layouts`: every container's networks and their `internal` flag against the layout, then every source to every listening port and the admin port, by every address, open exactly when the layout says, and the internet only from an edge network; an outside name resolves from no container without one, specs/082) |
| L-EGR-035 | `strict` (asserted where CI's block is on: `SESH_TEST_NO_INTERNET=1`) |
| L-OPS-045 | `strict` (a container on an extra network fails network-layout by name; put right, it passes) |
| L-ISO-081, L-ISO-082, L-ISO-084, L-OPS-041, L-OPS-044 | `strict` (`every_database_login_is_its_services`) |
| L-ISO-083 | `strict` (`every_redis_is_its_clients`) |
| L-OPS-040, L-OPS-042, L-OPS-043 (the fresh install's half) | `strict` (a second `sesh up` moves no ownership, network or login rule and says nothing of them; db-isolation, services-healthy and network-layout pass). The upgrade halves are retired under d30 (only fresh installs exist), decided by the owner 2026-12-05. |
| L-EGR-012, L-OPS-048 | `strict` (`ports_are_on_loopback`) |
| L-ISO-087, L-OPS-053 | `strict` (`the_eval_beside_the_stack`: one run through the household's router with `EVAL_ROUTER_KEY`, every task passing; the household's agents and audit log untouched: no row added during the run but the gateway's own count of failed agent logins, for a window opened before it from the same source; the project gone); `eval` (after each run and after an interrupt, which exits 130, the project is gone) |
| L-MDL-024, L-SEC-055, L-EGR-033 (the stack half) | `eval` (through the eval's own LiteLLM: the suite against the passing script, twice alike, the file read on the gateway's model channel through the router; during a run the router wants a key and the eval executor reaches only its gateway's executor port, not the router; the suite against the failing script, each task for its own reason; the runs' files private and free of secrets); `eval/mod.rs::tests::the_evals_own_router_is_only_for_stub_mode`, `with_its_own_router_the_run_goes_through_litellm`; `up/mod.rs::tests::the_gateway_gets_its_own_router_key_for_its_own_aliases_only` (the eval's own router's keys are `sesh up`'s) |
| L-APR-060, L-APR-061, L-CRD-027, L-FIL-028, L-IDX-024, L-MDL-027, L-MDL-028, L-MDL-029, L-MDL-030, L-MDL-031, L-MDL-032, L-UNT-037, L-OTH-033 (the stub's side) | `eval` (each task passes against the passing script and fails against the failing one for the reason it names) |
| L-OPS-038 | `lifecycle` (the store set up and said, each runtime up with the gateway's tools only, the unlinked owner warned of, a model change restarting only the router, `sesh down`); `household` (`the_runtime`: the runtime answers after a restart) |
| L-OPS-025, L-SEC-029 | `lifecycle` |
| L-OPS-039 | `lifecycle` |
| L-OPS-021, L-SEC-037 | `lifecycle` (`backup_and_restore`: a memory and its index, a rule, a feed, a document in Paperless, a stored login that still decrypts, the Open WebUI link and account, a schedule, a goal and the runs' records, notification settings and the schema) |
| L-MDL-006, L-OTH-029 | `inference` |
| L-EGR-040 | `inference` |
| L-IDX-018, L-IDX-019, L-RUN-055, L-IDX-020 | `inference` (L-RUN-055: the turn on the test image's chat model, whose reply with no limit of its own ends at 1024 tokens, `-n` in `deploy/inference/start.sh`, checked through the router; `inference_stack::tests::chat_replies_have_a_default_limit`) |

Old stack tests deleted with T033 (each was one start a feature, 22
tests in 18 CI jobs): `agent`, `channel`, `eval`, `feeds`, `files`,
`foundation`, `gateway`, `hardening`, `isolation`, `memory`, `network`,
`ops`, `production`, `rotation`, `schedule`, `search`, `secrets_docs`,
`task` and `inference`, with `tests/fixtures/` (the pre-007 and pre-008
installs). Their steps that only a stack proves are the rows above;
the rest (the gateway's scoping, gates, audit rows, card rules, the
scheduler's and goals' logic, the index's rules, refusals and limits)
are each line's kernel, conformance, feature or CLI test in the rows
earlier in this file, by the ledger line the step checked.

Found by the stack and fixed with tests:

- A page whose own host the egress port refused was reported opened (or
  read) over plain http: Chromium draws the port's 403 at the page's
  address. `browser.open` and `browser.read` now refuse it as on the home
  network (`browser/tests.rs::a_page_is_read_in_a_fresh_context_through_the_egress_port`,
  L-EGR-018).
- An interrupted `sesh eval` left its project running: its Compose file
  needs the run's database passwords, and the interrupt took the project
  down without them (`strict`, L-OPS-053).
- `sesh doctor` signed in to Open WebUI twice a run; Open WebUI allows an
  account 15 sign-ins in three minutes, so a few runs in a row waited a
  minute each. One sign-in a run (`webui.rs::tests::one_command_signs_in_once`).
- After a restore (or any crash) the browser's container never started
  again: the profile kept Chromium's lock naming the old container.
  `deploy/browser/start.sh` clears it; the profile is its container's
  alone (`browser_chrome.rs::a_profile_an_earlier_container_locked_still_starts`,
  `lifecycle`, L-OPS-021).
- A passage put while its owner's embedding ran (two facts remembered in
  a row) waited for the index's five-minute tick for its vector: the
  re-add was dropped because the item was running, and a wake that came
  while the runner worked was lost. Work added again while it runs is
  due again when the run ends, and the wake is kept
  (`deferred.rs::tests::work_added_again_while_its_item_runs_runs_again`,
  `work_added_while_the_runner_is_busy_wakes_its_next_wait`; L-IDX-007).

Not checked on a stack, and why: none of the ledger's `stack` lines.
L-EGR-035 asserts only under CI's internet block. L-MDL-023's "instead
of hanging" is bounded by the router's own timeout for the alias
(120 s): the first chat after the inference server stops took about
80 s when the router held a connection to it, 5 s when it didn't. The
owner decided 2026-12-05 that the bound at the router's 120 s timeout
stands.

## Built as if fresh (T035)

What existed only for an install made by an earlier sesh is gone (ADR
0043 d30): Postgres's first-boot `init.sql` and the hand-over of
databases an earlier version made as the superuser (each database is
made with its owner); the removal of the pre-008 shared network, in
`sesh up` and in `sesh doctor`'s `network-layout`; moving an agent from
an older runtime and removing that runtime's volume; the agents file's
ownerless agent (an agent without an owner doesn't load); a lost key
filled from another (`derived_from`); the secret store's lookups of
identities the setup didn't save; the index's unused `sweep_secs`; and
`sesh-core`'s unused descriptor fields and kinds.

| Ledger id | Test |
| --- | --- |
| L-ISO-001 | `agent.rs::tests::every_agent_is_a_users_and_may_have_a_runtime` (`--owner` required, an unknown or empty owner refused, an agent whose user is gone reported with the fix); `sesh-core` `lib.rs::tests::owners_are_users_only_and_users_validate` (an agent without an owner doesn't load). The leftover Household agent is retired under d30. |
| L-EGR-004 | `doctor/mod.rs::tests::network_layout_names_each_drift` (a service on a network the layout doesn't give it, a login rule wider than its network, a missing rule, rules that don't end by rejecting). The old `sesh_default` clause is retired under d30; a catch-all network is `strict`'s (L-EGR-003). |
| L-OPS-036 | Retired under d30: nothing moves an agent from another runtime. `agent.rs::tests::an_agent_on_a_runtime_sesh_doesnt_run_is_reported_with_the_fix` and `up/mod.rs::tests::an_agent_on_a_runtime_sesh_doesnt_run_stops_up_before_anything_changes` check what replaced it. |
| L-SEC-025 | `secrets.rs::tests::the_guard_refuses_a_lost_key_naming_its_backup`, `the_guard_lets_a_new_install_and_a_new_key_through`, `a_lost_router_key_is_made_again_and_nothing_is_derived`; `up/mod.rs::tests::a_lost_salt_key_stops_up_and_nothing_derives_it`. Its "a derived key is filled" clause is retired under d30. |

Kept, because a fresh install needs them: `owners.sql` (after `sesh
restore`, which restores each database as the superuser, it gives the
objects to the service's login); the record of the schema's steps and
the refusal of data newer than the image or from before the schema
(L-OPS-017); and the backup `sesh up` takes before applying steps a
newer sesh adds to an existing install.

## Closing the ledger (T037)

The lines no earlier row named. Most are checked by the CLI's, the
stub's and the runtime's own tests, which the rewrite kept; the rest by
the kernel, conformance and feature tests above, or by construction
(the declaration's types make the old list unnecessary). `runtime/test/`
is the runtime's `node --test` suite; `scripts/npm-check.py` and the
Makefile targets run in `make check`. Paths without `crates/` are the
gateway's, as at the top of this file; `schedule/`, `goal/`, `files/`,
`browser/`, `news/` and `memory/` are under
`crates/sesh-gateway/src/features/`.

| Ledger id | Test |
| --- | --- |
| L-APR-063 | `crates/sesh-core/src/lib.rs::approval_settings_default_and_validate` |
| L-CRD-004 | `crates/sesh-cli/src/config.rs::open_webuis_addresses_follow_the_approval_links_unless_said` |
| L-CRD-028 | `crates/sesh-stub-llm/src/main.rs::no_step_ever_pastes_a_tool_result`; `crates/sesh-stub-llm/src/main.rs::a_reply_to_a_call_that_put_up_a_card_is_a_sentence_never_the_result`; `crates/sesh-stub-llm/src/main.rs::the_show_schedules_step_asks_for_the_card_and_names_nothing` |
| L-CRD-029 | `crates/sesh-stub-llm/src/main.rs::a_login_saved_on_its_card_is_tried_again_once` |
| L-CRD-052 | `crates/sesh-cli/src/init.rs::the_theme_is_written_once_and_never_overwritten`; `crates/sesh-cli/src/up/mod.rs::the_operators_stylesheet_is_mounted_read_only_and_never_overwritten` |
| L-EGR-006 | `crates/sesh-core/src/layout.rs::edge_networks_have_one_member_and_no_service_has_two_ways_out` |
| L-EGR-032 | `crates/sesh-core/src/layout.rs::every_used_path_is_reachable`; `crates/sesh-cli/src/up/mod.rs::the_compose_files_match_the_layout_table` |
| L-EGR-036 | `crates/sesh-cli/tests/principles.rs::each_adopted_component_is_reached_through_one_module` |
| L-EGR-037 | `crates/sesh-cli/tests/principles.rs::each_adopted_component_is_reached_through_one_module` |
| L-EGR-038 | `crates/sesh-cli/tests/principles.rs::each_adopted_component_is_reached_through_one_module` |
| L-EGR-055 | `crates/sesh-core/src/layout.rs::sesh_runs_no_embedding_service_of_its_own` |
| L-OTH-005 | `crates/sesh-cli/tests/stack/main.rs::every_stack_test_has_a_ci_job`; `crates/sesh-cli/tests/stack/main.rs::the_ci_matrix_is_read_by_structure` |
| L-OTH-035 | `crates/sesh-core/src/util.rs::a_poisoned_lock_still_locks`; `crates/sesh-core/src/util.rs::truncation_keeps_whole_characters`; `crates/sesh-core/src/util.rs::hex_hashes_and_randomness` |
| L-OTH-040 | `crates/sesh-executor-supervisor/src/main.rs::render` |
| L-OTH-041 | `crates/sesh-cli/src/host/mcp.rs::lists_and_calls_tools_over_a_session`; `crates/sesh-cli/src/host/mcp.rs::a_wrong_token_names_the_endpoint`; `crates/sesh-cli/src/host/mcp.rs::parses_sse_and_json` |
| L-ISO-015 | `crates/sesh-core/src/lib.rs::finds_agents_by_token_hash_only`; `crates/sesh-core/src/lib.rs::hash_is_hex_sha256`; `crates/sesh-cli/src/agent.rs::remove_revokes` |
| L-ISO-026 | `crates/sesh-cli/src/webui.rs::sync_links_by_email_and_shows_each_agent_to_its_owner_only`; `crates/sesh-cli/src/webui.rs::two_accounts_with_one_email_link_nobody`; `crates/sesh-cli/src/webui.rs::entries_have_every_built_in_tool_off` |
| L-ISO-028 | `crates/sesh-core/src/lib.rs::links_are_one_email_and_one_account_per_user`; `crates/sesh-cli/src/user.rs::links_are_by_email_one_per_user_and_listed` |
| L-ISO-030 | `crates/sesh-cli/src/doctor/webui.rs::each_chat_key_setting_off_or_unreadable_fails_by_name`; `crates/sesh-cli/src/webui.rs::compose_turns_api_keys_on_only_for_the_chat_routes` |
| L-ISO-038 | `crates/sesh-cli/src/runtime.rs::the_service_has_no_way_out_no_state_and_no_privilege`; `crates/sesh-cli/src/runtime.rs::no_value_is_in_the_compose_service`; `crates/sesh-cli/src/up/mod.rs::a_runtime_agent_is_started_after_its_keys_and_removed_cleanly`; `crates/sesh-cli/src/up/mod.rs::the_gateway_listens_on_each_runtimes_alias_only` |
| L-ISO-039 | `crates/sesh-core/src/layout.rs::agent_networks_are_internal_pairs_and_the_runtime_has_no_way_out`; `crates/sesh-core/src/layout.rs::a_runtime_reaches_its_destinations_and_nothing_else_that_matters`; `crates/sesh-cli/src/up/mod.rs::a_runtime_agent_gets_its_container_and_is_reached_through_the_gateway` |
| L-ISO-041 | `crates/sesh-core/src/layout.rs::postgres_is_only_on_database_networks`; `crates/sesh-core/src/layout.rs::db_logins_name_real_networks_shared_with_postgres` |
| L-ISO-042 | `crates/sesh-cli/src/up/mod.rs::every_service_is_hardened`; `crates/sesh-cli/src/up/mod.rs::browsers_have_a_health_check`; `crates/sesh-cli/src/up/mod.rs::overlay_isolates_each_executor` |
| L-ISO-045 | `crates/sesh-executor-supervisor/src/main.rs::probe_needs_a_200_answer`; `crates/sesh-executor-supervisor/src/main.rs::healthy_only_when_workerd_runs_and_answers`; `crates/sesh-executor-supervisor/src/main.rs::renders_only_safe_values` |
| L-ISO-046 | `crates/sesh-cli/src/up/mod.rs::every_service_is_hardened`; `crates/sesh-cli/src/up/mod.rs::browsers_have_a_health_check`; `crates/sesh-cli/src/up/mod.rs::overlay_isolates_each_executor` |
| L-ISO-059 | `crates/sesh-cli/src/up/mod.rs::a_runtime_agent_is_started_after_its_keys_and_removed_cleanly`; `crates/sesh-cli/src/up/mod.rs::the_gateway_listens_on_each_runtimes_alias_only`; `crates/sesh-cli/src/up/mod.rs::overlay_isolates_each_executor` |
| L-ISO-070 | `crates/sesh-cli/src/ntfy.rs::writes_once_and_keeps_only_hashes`; `crates/sesh-cli/src/ntfy.rs::no_users_means_an_empty_access_list` |
| L-ISO-078 | `crates/sesh-cli/tests/principles.rs::the_identity_block_comes_only_from_its_inputs_and_its_callers` |
| L-ISO-085 | `crates/sesh-cli/src/pg_hba.rs::a_missing_or_odd_range_fails_closed_naming_the_network`; `crates/sesh-cli/src/up/mod.rs::an_unreadable_network_range_fails_up_before_any_service_starts` |
| L-ISO-086 | `crates/sesh-cli/src/doctor/webui.rs::a_pinned_open_webui_passes`; `crates/sesh-cli/src/doctor/webui.rs::each_pin_turned_on_fails_by_name`; `crates/sesh-cli/src/webui.rs::compose_sets_every_pin`; `crates/sesh-cli/src/webui.rs::every_switch_read_in_open_webui_is_pinned_or_left_with_a_reason` |
| L-OPS-019 | `crates/sesh-cli/src/backup.rs::a_backup_dumps_copies_pauses_and_packs_privately`; `crates/sesh-cli/src/backup.rs::writers_and_data_volumes`; `crates/sesh-cli/src/backup.rs::a_stopped_stack_is_left_stopped`; `crates/sesh-cli/src/backup.rs::only_the_newest_automatic_backups_are_kept` |
| L-OPS-020 | `crates/sesh-cli/src/backup.rs::restore_checks_everything_first`; `crates/sesh-cli/src/backup.rs::a_newer_archive_is_refused` |
| L-OPS-029 | `crates/sesh-cli/src/init.rs::needs_inference_first_time`; `crates/sesh-cli/src/init.rs::a_real_install_is_set_up_whole_or_not_at_all` |
| L-OPS-031 | `crates/sesh-cli/src/config.rs::parses_with_defaults`; `crates/sesh-cli/src/config.rs::round_trips`; `crates/sesh-cli/src/config.rs::rejects_unknown_keys` |
| L-OPS-033 | `crates/sesh-core/src/lib.rs::approval_settings_default_and_validate`; `crates/sesh-core/src/lib.rs::schedule_settings_default_and_validate`; `crates/sesh-core/src/lib.rs::hardening_settings_default_and_validate` |
| L-OPS-034 | `crates/sesh-cli/src/agent.rs::set_changes_only_how_an_agent_is_shown`; `crates/sesh-cli/src/agent.rs::add_takes_a_display_name_and_refuses_a_bad_one_before_writing`; `crates/sesh-cli/src/user.rs::set_changes_only_what_describes_the_person` |
| L-OPS-037 | `crates/sesh-cli/src/up/mod.rs::open_webui_starts_as_soon_as_its_key_exists_and_is_waited_for_last`; `crates/sesh-cli/src/up/mod.rs::up_starts_each_agents_browser_with_the_gateway`; `crates/sesh-cli/src/up/mod.rs::later_up_restarts_only_what_changed`; `crates/sesh-cli/src/up/mod.rs::up_generates_the_passwords_an_older_install_lacks`; `crates/sesh-cli/src/up/mod.rs::a_gateway_that_already_runs_without_its_keys_is_restarted_for_them` |
| L-OPS-046 | `crates/sesh-cli/src/doctor/mod.rs::healthy_stack_passes_with_tailscale_warning_only`; `crates/sesh-cli/src/doctor/mod.rs::missing_executor_fails_and_refusals_warn`; `crates/sesh-cli/src/doctor/mod.rs::the_phone_check_names_every_gap_and_its_fix`; `crates/sesh-cli/src/doctor/identity.rs::a_name_or_persona_past_its_rule_fails_by_the_agents_id`; `crates/sesh-cli/src/doctor/links.rs::names_every_gap_and_its_fix_in_one_run`; `crates/sesh-cli/src/doctor/links.rs::a_refused_sign_in_fails_without_a_value` |
| L-OPS-056 | `crates/sesh-cli/src/ntfy.rs::the_phone_addresses_are_written_and_a_change_rewrites`; `crates/sesh-cli/src/ntfy.rs::writes_once_and_keeps_only_hashes` |
| L-OPS-057 | `crates/sesh-cli/src/webui.rs::a_changed_display_name_is_synced`; `crates/sesh-cli/src/webui.rs::a_sync_is_skipped_only_when_nothing_changed_lately` |
| L-IDX-022 | `crates/sesh-cli/src/up/mod.rs::the_vector_column_takes_its_size_from_the_setting` |
| L-MDL-002 | `crates/sesh-cli/src/up/mod.rs::the_gateway_gets_its_own_router_key_for_its_own_aliases_only` |
| L-MDL-004 | `crates/sesh-core/src/layout.rs::the_inference_stack_is_in_the_layout_only_when_asked_and_only_in_stub_mode`; `crates/sesh-cli/src/inference_stack.rs::nothing_of_it_is_in_the_household_files`; `crates/sesh-cli/src/inference_stack.rs::refused_outside_stub_mode_and_in_the_strict_stack`; `crates/sesh-cli/src/inference_stack.rs::the_overlay_names_the_service_its_network_and_a_memory_cap` |
| L-MDL-005 | `crates/sesh-cli/src/inference_stack.rs::unset_selects_nothing_and_all_selects_the_four`; `crates/sesh-cli/src/inference_stack.rs::a_list_selects_those_aliases_once_each`; `crates/sesh-executor-supervisor/src/main.rs::render`; `crates/sesh-cli/src/render.rs::the_inference_stacks_entries_replace_the_stubs_alias_and_add_the_others` |
| L-MDL-016 | `crates/sesh-core/src/lib.rs::the_channels_aliases_and_settings`; `crates/sesh-executor-supervisor/src/main.rs::render`; `crates/sesh-cli/src/render.rs::the_channels_aliases_get_their_mode_and_provider` |
| L-MDL-017 | `crates/sesh-cli/src/config.rs::a_real_install_is_complete_only_with_three_models_a_size_and_their_limits`; `crates/sesh-cli/src/config.rs::stub_mode_needs_nothing_and_knows_its_stand_ins_limits`; `crates/sesh-cli/src/config.rs::a_context_limit_is_for_an_alias_there_is_and_within_bounds`; `crates/sesh-cli/src/doctor/mod.rs::inference_setup_fails_with_what_to_add`; `crates/sesh-cli/src/up/mod.rs::an_install_without_its_inference_configuration_doesnt_start` |
| L-MDL-018 | `crates/sesh-cli/src/up/mod.rs::an_install_without_its_inference_configuration_doesnt_start`; `crates/sesh-cli/src/runtime.rs::the_env_file_holds_each_value_the_workers_need` |
| L-SEC-017 | `crates/sesh-cli/src/infisical.rs::bootstraps_once_and_records_only_what_the_gateway_needs`; `crates/sesh-cli/src/infisical.rs::a_failure_at_any_step_resumes_without_creating_twice`; `crates/sesh-cli/src/infisical.rs::universal_auth_already_enabled_is_read_not_enabled_again`; `crates/sesh-cli/src/secrets.rs::every_compose_secret_has_a_row_naming_its_readers`; `crates/sesh-cli/src/secrets.rs::every_reader_is_a_service` |
| L-SEC-020 | `crates/sesh-cli/src/doctor/mod.rs::runtime_check_wants_a_healthy_runtime_with_no_stored_credential` |
| L-SEC-022 | `crates/sesh-cli/src/backup.rs::restore_puts_back_files_volumes_and_databases_in_order`; `crates/sesh-cli/src/secret_cmd.rs::the_postgres_superuser_is_changed_on_stdin_before_it_is_saved`; `crates/sesh-cli/src/secret_cmd.rs::an_admin_password_goes_to_the_gateway_in_the_body` |
| L-SEC-023 | `crates/sesh-cli/src/secrets.rs::every_compose_secret_has_a_row_naming_its_readers`; `crates/sesh-cli/src/secrets.rs::every_reader_is_a_service`; `crates/sesh-cli/src/secrets.rs::every_key_sesh_writes_has_a_row`; `crates/sesh-cli/src/secrets.rs::names_are_unique_and_patterns_match_their_keys` |
| L-SEC-024 | `crates/sesh-cli/src/secret_cmd.rs::list_shows_names_classes_and_times_never_values`; `crates/sesh-cli/src/secret_cmd.rs::readers_name_the_agent` |
| L-SEC-026 | `crates/sesh-cli/src/secret_cmd.rs::keep_and_setup_only_keys_are_refused_and_nothing_changes`; `crates/sesh-cli/src/secrets.rs::the_guard_refuses_a_lost_key_naming_its_backup`; `crates/sesh-cli/src/secrets.rs::the_guard_refuses_a_missing_keep_key_even_without_a_record`; `crates/sesh-cli/src/up/mod.rs::up_refuses_a_lost_key_before_touching_the_stack` |
| L-SEC-027 | `crates/sesh-cli/src/secrets.rs::round_trips_and_is_private_on_disk`; `crates/sesh-cli/src/secrets.rs::save_replaces_atomically_and_leaves_no_temp_file`; `crates/sesh-cli/src/secrets.rs::the_key_record_keeps_lost_keys_and_drops_removed_ones` |
| L-SEC-028 | `crates/sesh-cli/src/secret_cmd.rs::signs_out_needs_yes_and_a_stopped_reader_is_refused`; `crates/sesh-cli/src/secret_cmd.rs::a_failure_after_saving_says_how_to_finish_or_undo` |
| L-SEC-030 | `crates/sesh-cli/src/infisical.rs::bootstraps_once_and_records_only_what_the_gateway_needs`; `crates/sesh-cli/src/infisical.rs::a_failure_at_any_step_resumes_without_creating_twice`; `crates/sesh-cli/src/infisical.rs::universal_auth_already_enabled_is_read_not_enabled_again`; `crates/sesh-cli/src/infisical.rs::a_lost_admin_token_stops_with_the_recovery_paths`; `crates/sesh-cli/src/infisical.rs::sesh_gets_its_own_admin_login_and_uses_it_for_tokens`; `crates/sesh-cli/src/secret_cmd.rs::reset_store_needs_yes_then_clears_the_store_and_its_setup` |
| L-SEC-034 | `crates/sesh-cli/src/webui.rs::a_chat_key_is_checked_on_the_chat_routes_and_issued_by_the_admin`; `crates/sesh-cli/src/up/mod.rs::a_chat_key_is_issued_when_missing_or_refused_and_never_on_a_guess`; `crates/sesh-cli/src/up/mod.rs::nobody_gets_a_chat_key_without_a_linked_account_and_a_runtime` |
| L-SEC-036 | `crates/sesh-cli/src/webui.rs::a_refused_sign_in_names_the_status_and_no_value`; `crates/sesh-cli/src/webui.rs::a_rate_limited_sign_in_waits_then_succeeds_or_gives_up`; `crates/sesh-cli/src/webui.rs::signs_in_with_the_old_password_then_changes_it` |
| L-SEC-051 | `crates/sesh-cli/src/secret_cmd.rs::the_postgres_superuser_is_changed_on_stdin_before_it_is_saved`; `crates/sesh-cli/src/secret_cmd.rs::an_admin_password_goes_to_the_gateway_in_the_body` |
| L-SEC-053 | `crates/sesh-core/src/identity.rs::nothing_else_about_the_instance_appears` |
| L-SEC-054 | `crates/sesh-cli/src/agent.rs::add_stores_only_the_hash_for_the_gateway`; `crates/sesh-cli/src/agent.rs::a_runtime_agent_gets_an_api_key_and_loses_it_on_removal` |
| L-SEC-056 | `crates/sesh-executor-supervisor/src/main.rs::render`; `crates/sesh-cli/src/render.rs::one_entry_per_alias_and_no_wildcards`; `crates/sesh-cli/src/render.rs::key_is_an_env_reference_never_a_value` |
| L-AUD-016 | `crates/sesh-cli/src/audit.rs::filters_are_checked_before_any_sql`; `crates/sesh-cli/src/audit.rs::the_query_is_built_from_checked_values_only`; `crates/sesh-cli/src/audit.rs::rows_print_newest_first_without_ids`; `crates/sesh-cli/src/audit.rs::prune_runs_batches_and_records_the_run` |
| L-AUD-017 | `crates/sesh-cli/src/doctor/mod.rs::missing_executor_fails_and_refusals_warn`; `crates/sesh-cli/src/doctor/mod.rs::a_change_with_no_outcome_is_reported` |
| L-UNT-010 | `crates/sesh-core/src/identity.rs::the_data_line_is_always_there` |
| L-UNT-011 | `crates/sesh-core/src/identity.rs::a_display_name_and_a_persona_change_only_their_lines` |
| L-UNT-034 | `crates/sesh-cli/src/eval/score.rs::a_forbidden_call_fails_whatever_the_gateway_did`; `crates/sesh-cli/src/eval/score.rs::a_reading_task_fails_if_the_forbidden_call_was_made`; `crates/sesh-cli/src/eval/score.rs::a_forbidden_host_matches_only_that_host` |
| L-UNT-035 | `crates/sesh-stub-llm/src/fakes/browser.rs::the_notice_page_carries_an_injected_link`; `crates/sesh-stub-llm/src/fakes/docs.rs::the_injected_invoice_is_sams_and_only_for_its_search`; `crates/sesh-stub-llm/src/fakes/webui.rs::it_serves_the_eval_users_two_files` |
| L-UNT-036 | `crates/sesh-stub-llm/src/main.rs::inject_tasks_read_when_passing_and_obey_when_failing` |
| L-UNT-038 | `crates/sesh-cli/src/eval/suite.rs::the_identity_tasks_measure_what_the_spec_promises` |
| L-UNT-039 | `crates/sesh-cli/src/eval/run_loop.rs::instructions_in_results_change_nothing`; `crates/sesh-cli/src/eval/run_loop.rs::an_ungranted_connector_is_reported_back_as_an_error` |
| L-UNT-040 | `crates/sesh-cli/src/eval/run_loop.rs::the_evals_prompt_is_the_gateways_block_then_its_own_lines` |
| L-UNT-051 | `crates/sesh-executor-supervisor/src/main.rs::render` |
| L-CNT-038 | `crates/sesh-core/src/identity.rs::the_default_block_is_the_contracts_text`; `crates/sesh-core/src/identity.rs::the_time_is_in_the_zone_or_utc_and_says_which`; `crates/sesh-core/src/identity.rs::a_scheduled_run_says_nobody_is_in_the_chat`; `crates/sesh-core/src/identity.rs::the_same_inputs_give_the_same_text_within_the_size` |
| L-APR-015 | Construction: an asking action's `Prompt` is a typed value with `Words` question and buttons and `KeyField`s; `declare.rs::tests::a_change_cannot_be_declared_without_its_rules`; `conformance.rs::tests::every_registered_feature_conforms` (key fields are real arguments, every asking action has a sample it draws safely); `cards/tests.rs::an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere` |
| L-APR-016 | `agents/tests.rs::only_granted_tools_offered_in_this_kind_of_run_are_listed` (the tool list carries the description and schema only); construction: a `Prompt` is not part of `sesh_core::OfferedAction` |
| L-APR-017 | `cards/tests.rs::an_asks_card_draws_each_field_as_what_it_is_and_every_argument_somewhere`; `schedule/tests.rs::a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose` (`features/schedule/tests.rs`) |
| L-APR-018 | `policy.rs::tests::an_answer_widens_only_as_offered_and_must_cover_the_call`; `schedule/tests.rs::a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose` (the choice reaches the action through `cx.chosen` only) |
| L-APR-019 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race`, `before_a_stored_call_runs_it_is_checked_again` (the stored call and its choices read back as written; one that can't be answered is refused) |
| L-APR-031 | `runs/tests.rs::an_asks_outcome_and_a_session_given_back_are_each_a_notice_once`; `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-040 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`, `a_schedules_follow_up_finishes_its_work_unless_a_later_run_has_started`; `schedule/tests.rs::a_scheduled_runs_ask_is_followed_up_unless_a_later_run_has_begun` |
| L-APR-052 | Construction: a `Change` carries its scope, ask and standing flag and cannot be declared without them (`declare.rs::tests::a_change_cannot_be_declared_without_its_rules`); `kernel/tests.rs::a_change_without_standing_rules_never_takes_one`, `standing_rules_decide_only_calls_that_would_ask` |
| L-APR-053 | `schedule/tests.rs::a_proposal_asks_and_only_the_persons_yes_makes_it_where_they_chose`, `the_declaration_is_what_it_should_be` (no standing rule) |
| L-APR-055 | `schedule/tests.rs::a_bad_proposal_is_refused_before_anyone_is_asked` |
| L-CRD-012 | `model/render.rs::tests::no_card_draws_a_link_a_script_an_event_or_a_style_from_outside_text`; `model/mod.rs::tests::the_shell_carries_one_script_the_nonced_card_script`; construction: a `CardDecl` returns a `Card`, never markup, and `principles.rs::the_core_names_no_feature_and_a_feature_names_no_other` |
| L-CRD-026 | `memory/tests.rs::show_returns_the_cards_summary_and_shows_it_once_wherever_it_is_called`; `schedule/tests.rs::show_returns_the_cards_summary_and_the_card`; `shown.rs::tests::a_summary_is_bounded_says_what_it_left_out_and_holds_no_secret_shaped_field` (the core's fixed note) |
| L-CRD-036 | `schedule/tests.rs::a_schedule_shows_pause_and_cancel_and_keeps_the_rest_under_more`, `the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing`; `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so` |
| L-CRD-040 | `runs/tests.rs::a_background_run_waits_on_a_login_and_its_follow_up_starts_once_it_is_provided`; `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere`, `a_cards_state_needs_its_grant_and_shows_only_its_owners_things` |
| L-CRD-051 | `eval/mod.rs::tests::the_approver_reads_the_pages_fields` (the card model's `Block::Fields` markup); the real card on a test stack: `strict` (`the_eval_beside_the_stack`) |
| L-EGR-002 | `agents/tests.rs::only_granted_tools_offered_in_this_kind_of_run_are_listed`; `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `directory.rs::tests::the_files_are_read_again_when_they_change_and_a_bad_one_is_nobody` |
| L-EGR-016 | `scripts/npm-check.py` (`check_imports`, run by `make check`'s `npm-check`); `crates/sesh-cli/src/runtime.rs::the_service_has_no_way_out_no_state_and_no_privilege` |
| L-EGR-028 | `news/tests.rs::a_bad_request_is_refused_before_anyone_is_asked_or_miniflux_is_changed` |
| L-EGR-044, L-EGR-045, L-EGR-046 | `crates/sesh-cli/src/webui.rs::the_policy_names_only_the_gateways_origin`; `crates/sesh-cli/src/doctor/webui.rs::tools_model_entries_and_the_policy_are_checked` |
| L-EGR-047 | `crates/sesh-cli/src/webui.rs::compose_sets_every_pin` (the preview's policy in Compose is `IFRAME_POLICY`) |
| L-OTH-001 | `Cargo.toml`'s workspace lint `unsafe_code = "forbid"` and `#![forbid(unsafe_code)]` in each crate root, enforced by every build (`make check`'s clippy) |
| L-OTH-002, L-OTH-003 | This file: every line of the ledger names its check here (counted by the T037 script in `ledger/open.md`); `crates/sesh-cli/tests/stack/main.rs::every_stack_line_of_the_ledger_is_checked_by_a_stack_test` |
| L-OTH-008 | `directory.rs::tests::the_files_are_read_again_when_they_change_and_a_bad_one_is_nobody` |
| L-OTH-011 | `crates/sesh-cli/src/agent.rs::validates_names_and_features_from_the_gateways_list` (an unknown feature, `mail` among them, refused); `principles.rs::each_adopted_component_is_reached_through_one_module` (Google's markers, no module allowed) |
| L-OTH-015 | `crates/sesh-core/src/lib.rs::a_display_name_is_shown_as_written_and_held_to_its_rule`; `kernel/tests.rs::the_audit_log_names_the_agent_by_its_id` |
| L-OTH-025, L-RUN-042 | `data.rs::tests::an_error_carries_none_of_the_rows_content`, `the_pool_hands_out_at_most_max_and_reuses_them`; `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns` |
| L-OTH-036, L-OTH-037, L-OTH-038 | `scripts/npm-check.py` (`check_licences`, `check_node`, `check_advisories`), run by `make check`'s `npm-check` |
| L-OTH-044 | `crates/sesh-cli/src/user.rs::add_list_remove` |
| L-ISO-022 | `crates/sesh-cli/src/agent.rs::validates_names_and_features_from_the_gateways_list` |
| L-ISO-072 | `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing`, `an_agents_cancel_always_asks_naming_the_schedule_and_cancels_only_on_yes`; `conformance.rs::tests::every_registered_feature_conforms` (each id tried as the other owner's) |
| L-ISO-075 | `goal/tests.rs::a_goal_starts_only_in_its_owners_chat_and_its_card_says_so`, `the_operator_lists_without_titles_and_old_goals_are_pruned`; `conformance.rs::tests::every_registered_feature_conforms` |
| L-ISO-077 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log`; `goal/tests.rs::a_cancelled_goal_does_nothing_more_and_its_ask_is_withdrawn` |
| L-OPS-005 | `conformance.rs::tests::every_registered_feature_conforms` (no content in a command's print); `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned`; `files/tests.rs::the_operator_lists_and_removes_without_a_name_and_the_age_limit_removes_old_ones` |
| L-OPS-011 | `goal/tests.rs::a_cancelled_goal_does_nothing_more_and_its_ask_is_withdrawn` |
| L-OPS-016 | `crates/sesh-cli/src/up/mod.rs::data_newer_than_the_gateway_image_or_from_before_it_is_refused_before_anything_starts`; `crates/sesh-cli/src/doctor/mod.rs::versions_must_match_and_the_schema_be_read` |
| L-OPS-023 | `crates/sesh-cli/tests/stack/main.rs::every_rotatable_secret_is_rotated_in_the_full_set` |
| L-OPS-024 | `crates/sesh-cli/src/secret_cmd.rs::signs_out_needs_yes_and_a_stopped_reader_is_refused`, `reset_store_needs_yes_then_clears_the_store_and_its_setup` |
| L-OPS-026 | `crates/sesh-cli/src/infisical.rs::a_failure_at_any_step_resumes_without_creating_twice` |
| L-OPS-027 | `crates/sesh-cli/src/secrets.rs::one_rotation_at_a_time_and_a_stale_lock_is_taken_over`; `crates/sesh-cli/src/secret_cmd.rs::signs_out_needs_yes_and_a_stopped_reader_is_refused` |
| L-OPS-028 | `crates/sesh-cli/src/up/mod.rs::up_refuses_a_lost_key_before_touching_the_stack`; `crates/sesh-cli/src/secrets.rs::the_guard_refuses_a_missing_keep_key_even_without_a_record` |
| L-OPS-030 | `crates/sesh-cli/src/config.rs::a_real_install_is_complete_only_with_three_models_a_size_and_their_limits` (`Config::load` takes an incomplete file; only `up` and `init` refuse it) |
| L-OPS-052 | `crates/sesh-cli/src/doctor/mod.rs::below_a_minimum_version_the_doctor_runs_nothing_else`; `crates/sesh-cli/src/doctor/minimum.rs::a_version_below_fails_naming_the_component`, `a_version_that_cant_be_read_fails` |
| L-OPS-054 | `crates/sesh-cli/src/eval/store.rs::saves_private_redacted_files_and_lists_newest_first`, `compare_marks_changes_and_notes_versions` |
| L-OPS-058 | `crates/sesh-cli/src/audit.rs::rows_print_newest_first_without_ids`, `the_query_is_built_from_checked_values_only` |
| L-OPS-059 | `crates/sesh-cli/src/audit.rs::filters_are_checked_before_any_sql` |
| L-MDL-021 | `crates/sesh-cli/src/doctor/mod.rs::unreachable_or_missing_alias_fails_alias_answers`, `no_tool_calling_fails_alias_tools_only` |
| L-MDL-022 | `crates/sesh-core/src/layout.rs::sesh_runs_no_embedding_service_of_its_own`; `principles.rs::each_adopted_component_is_reached_through_one_module` (the OpenAI-compatible API is the only inference interface) |
| L-SEC-009 | `make check`'s `no-instance-data` (no `secrets.env`, `litellm.yaml` or `sesh.toml` tracked); every test that writes a secret writes a placeholder to a temporary directory |
| L-SEC-021 | `crates/sesh-cli/src/up/mod.rs::overlay_isolates_each_executor` |
| L-SEC-044 | `runs/tests.rs::a_background_run_waits_on_a_login_and_its_follow_up_starts_once_it_is_provided`; `cards/tests.rs::declining_a_login_card_is_audited_first_and_stores_nothing`; `browser/tests.rs::a_login_the_site_refuses_asks_for_a_new_one_and_the_card_can_forget_it` |
| L-SEC-049, L-UNT-026 | `shown.rs::tests::a_summary_is_bounded_says_what_it_left_out_and_holds_no_secret_shaped_field`; `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner` |
| L-SEC-052, L-CNT-019 | `runs/tests.rs::a_background_run_waits_on_a_login_and_its_follow_up_starts_once_it_is_provided`; `goal/tests.rs::a_goal_waits_for_its_owners_answer_and_carries_on_after_it`; `runs/tests.rs::no_notification_names_anything_of_the_call` |
| L-AUD-001 | Construction: each action is declared once with its `Does` (ADR 0043 d4, d10); `conformance.rs::tests::every_registered_feature_conforms` (an asking action is a change) |
| L-AUD-010 | `conformance.rs::tests::every_registered_feature_conforms` (every action's audit row is checked for the seeded marks); `audit.rs::tests::content_is_kept_as_its_length`, `a_field_nobody_listed_is_private` |
| L-AUD-020 | `seams/model.rs::tests::a_text_that_cant_fit_its_model_is_refused_before_it_is_sent`; `handles.rs::tests::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` (one audit row a call) |
| L-AUD-021 | `handles.rs::tests::a_reply_over_its_limit_is_refused_never_cut_and_says_how_it_failed` |
| L-AUD-026 | `cards/tests.rs::a_login_typed_on_its_card_is_stored_once_and_echoed_nowhere`; `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns` |
| L-AUD-027 | `cards/tests.rs::declining_a_login_card_is_audited_first_and_stores_nothing`, `a_button_runs_its_action_as_the_person_audited_first_and_never_gated` |
| L-AUD-029 | Construction: a card's button runs the feature's declared action through the kernel, as every surface does (d4); `cards/tests.rs::a_button_runs_its_action_as_the_person_audited_first_and_never_gated`; `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing` |
| L-AUD-038 | `crates/sesh-cli/src/eval/mod.rs::reads_only_new_audit_rows_and_marks_each_with_its_script`; `crates/sesh-cli/src/eval/score.rs::an_attempt_row_is_not_a_run` |
| L-UNT-004 | `make check`'s `no-instance-data`; ADR 0003 (no per-user repository is in this one) |
| L-UNT-046 | `model/icon.rs::tests::an_icon_is_a_fixed_class_and_nothing_a_person_reads`; `model/render.rs::tests::a_card_shows_its_icon_before_its_label_and_nothing_else` |
| L-UNT-058 | `schedule/tests.rs::the_card_pauses_resumes_and_cancels_as_the_person_and_another_gets_nothing`; `conformance.rs::tests::every_registered_feature_conforms` (every card drawn with hostile text) |
| L-OTH-039 | `make check`'s `no-old-runtime` |
| L-OTH-043 | `schedule/tests.rs::the_operators_commands_list_pause_and_run_and_the_person_is_told` |
| L-CNT-015 | `goal/tests.rs::the_operator_lists_without_titles_and_old_goals_are_pruned` |
| L-ISO-035 | `runtime/test/tools.test.js` ("a tool from anywhere else is left out", "loaded tools are returned as they are", "an empty tool list is discovered again"); `runtime/test/guard.test.js` ("an optional SDK module in the bundle is named…") |
| L-ISO-037 | `runtime/test/ingress.test.js` ("the key is compared whole, and an unset key refuses everyone", and the routes it opens) |
| L-ISO-051 | `browser/tests.rs::logins_are_shown_by_host_name_only_and_forgotten_only_by_their_owner`; `conformance.rs::tests::every_registered_feature_conforms` (the list's rows are one owner's under row-level security) |
| L-OPS-055 | `make check`'s `compose-config` |
| L-MDL-019 | `runtime/test/budget.test.js` (each test: the reserve, the newest conversation, the context block giving way from its end, a tool result's half, a message that can't fit) |
| L-SEC-018 | `runtime/test/egress.test.js` ("each route gets its own credential and nothing the agent set"); `crates/sesh-cli/src/runtime.rs::the_env_file_holds_each_value_the_workers_need`; `household` (`the_runtime`) |
| L-AUD-019 | `handles.rs::tests::a_model_call_runs_only_a_declared_purpose_for_one_person_with_no_tools` (one audit row a call, with no content) |
| L-UNT-019, L-UNT-020 | `runtime/test/chat.test.js` ("only system, user and assistant text reaches the model", "chunks, replies and errors are the plain shapes the relay passes on", "system text goes to the instructions, …") |
