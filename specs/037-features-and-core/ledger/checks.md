# Ledger: the checks written so far

Part of the ledger of guarantees (specs/037, ADR 0043 decision 22). Each
row names a ledger line and a test in the new suite that checks it. A
line with a part that belongs to a later phase says which part is
checked; the rest waits for the phase named.

`kernel/tests.rs` is `crates/sesh-gateway/src/core/kernel/tests.rs`;
`conformance.rs` is `crates/sesh-gateway/src/core/testing/conformance.rs`;
`runs/tests.rs` is `crates/sesh-gateway/src/core/runs/tests.rs`;
`deferred.rs` is `crates/sesh-gateway/src/core/deferred.rs`.

| Ledger id | Test |
| --- | --- |
| L-ISO-002 | `kernel/tests.rs::an_agent_whose_owner_is_gone_gets_no_scope` |
| L-ISO-003 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read`; `conformance.rs::tests::the_test_feature_conforms` |
| L-ISO-004 | `kernel/tests.rs::a_handler_sees_only_its_owners_rows`; `crates/sesh-gateway/src/core/data.rs::tests::a_statement_without_an_owner_clause_sees_only_its_owner` |
| L-ISO-006 | `conformance.rs::tests::the_test_feature_conforms`; `kernel/tests.rs::a_handlers_refusal_rolls_back_what_it_wrote` (cards' surface: T013) |
| L-ISO-007 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-ISO-008 | `kernel/tests.rs::a_run_grants_nothing` |
| L-ISO-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row` (the capability's refusals: T008) |
| L-ISO-010 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row` (the kernel's half; `search` and `describe`: T008) |
| L-ISO-071 | `kernel/tests.rs::the_operators_rule_commands_check_every_value` |
| L-APR-001 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-APR-002 | `kernel/tests.rs::nothing_an_agent_adds_to_its_arguments_is_read` |
| L-APR-004 | `kernel/tests.rs::a_person_or_the_operator_acts_without_a_gate_and_is_always_audited` |
| L-APR-006 | `kernel/tests.rs::a_changed_call_or_another_agent_needs_its_own_approval` |
| L-APR-021 | `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found` (a card's shell: T013) |
| L-APR-022 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-023 | `kernel/tests.rs::approving_runs_the_stored_call_exactly_once_even_in_a_race` |
| L-APR-024 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` (what the page says afterwards: T013) |
| L-APR-025 | `kernel/tests.rs::before_a_stored_call_runs_it_is_checked_again` |
| L-APR-026 | `kernel/tests.rs::an_ask_runs_only_under_the_owner_it_was_made_for` |
| L-APR-027 | `kernel/tests.rs::a_call_cut_off_by_a_restart_is_never_run_again` |
| L-APR-028 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call` (the legacy `approved` state is gone: open question 13) |
| L-APR-029 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-030 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-APR-032 | `kernel/tests.rs::the_hold_returns_an_answer_given_while_it_waits` (cancelling the wait: T008) |
| L-APR-033 | `kernel/tests.rs::an_unanswered_ask_is_no_error_and_a_channel_down_refuses` |
| L-APR-034 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel`; `runs/tests.rs::no_notification_names_anything_of_the_call` (its delivery on the notification channel; the link's fragment is the ntfy client's, T013) |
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
| L-SEC-043 | `kernel/tests.rs::an_asks_secret_reaches_only_the_approval_channel`; `runs/tests.rs::no_notification_names_anything_of_the_call`; `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` |
| L-AUD-002 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns`; `conformance.rs::tests::the_test_feature_conforms` |
| L-AUD-003 | `kernel/tests.rs::a_change_is_audited_before_and_after_and_a_read_once` |
| L-AUD-004 | `kernel/tests.rs::a_change_that_acted_but_could_not_record_its_outcome_says_so` |
| L-AUD-005 | `kernel/tests.rs::with_the_audit_log_refusing_writes_nothing_acts_and_nothing_returns` |
| L-AUD-006 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-007 | `kernel/tests.rs::an_agents_change_that_asks_changes_nothing_until_the_person_says_yes` |
| L-AUD-008 | `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once` |
| L-AUD-009 | `kernel/tests.rs::every_refusal_at_the_boundary_has_its_status_and_one_audit_row`; `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; `kernel/tests.rs::standing_rules_decide_only_calls_that_would_ask` (a bad agent token: T008, with the login limiter) |
| L-AUD-013 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones` |
| L-AUD-014 | `conformance.rs::tests::the_test_feature_conforms` (asks and standing rules; forms: T013) |
| L-AUD-015 | `kernel/tests.rs::the_gateways_role_may_only_add_audit_rows_and_prune_old_ones`; `deferred.rs::tests::the_audit_logs_retention_prunes_old_rows_and_audits_that_it_did`; `deferred.rs::tests::the_core_starts_every_job_under_the_supervisor` (the setting's bounds: cli) |
| L-AUD-037 | `kernel/tests.rs::the_audit_log_names_the_agent_by_its_id` (the gateway's half) |
| L-CNT-001 | `kernel/tests.rs::a_denied_or_expired_ask_never_runs_and_keeps_nothing_of_the_call`; `kernel/tests.rs::an_identical_call_waits_then_collects_the_outcome_once`; `kernel/tests.rs::an_outcome_nobody_collects_is_erased_when_its_hold_ends` |
| L-CNT-002 | `crates/sesh-gateway/src/core/audit.rs::tests::content_is_kept_as_its_length`; `crates/sesh-gateway/src/core/audit.rs::tests::ids_choices_sites_and_numbers_stay`; `crates/sesh-gateway/src/core/audit.rs::tests::long_ids_lists_and_depth_are_cut` |
| L-CNT-003 | `crates/sesh-gateway/src/core/audit.rs::tests::a_field_nobody_listed_is_private` |
| L-CNT-005 | `crates/sesh-gateway/src/core/audit.rs::tests::a_url_is_its_host_and_a_place_is_hidden` |
| L-CNT-006 | `crates/sesh-gateway/src/core/audit.rs::tests::a_reason_is_cut_to_120_characters` |
| L-AUD-036 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-CNT-007 | `runs/tests.rs::no_notification_names_anything_of_the_call` (the stored summary: the approval card, T013) |
| L-CNT-016 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` (a schedule's and a goal's own rows: T024, T025) |
| L-CNT-017 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat`; `runs/tests.rs::no_notification_names_anything_of_the_call` |
| L-CNT-021 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-CNT-022 | `runs/tests.rs::old_ended_runs_are_pruned_with_their_records_but_never_one_waiting_to_post` (the core's runs; "after its goal ends": T025) |
| L-CNT-023 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` (no error text is kept at all) |
| L-CNT-027 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` (the relay's `embeds` events: T012) |
| L-CNT-031 | `deferred.rs::tests::deferred_work_runs_after_commit_and_names_its_thing_by_id_only` |
| L-ISO-025 | `runs/tests.rs::no_notification_names_anything_of_the_call` (only that owner answers: `kernel/tests.rs::a_wrong_secret_decides_nothing_and_an_unknown_ask_is_not_found`; the grant's binding: T013) |
| L-ISO-076 | `runs/tests.rs::a_chat_that_is_gone_or_not_the_owners_gives_way_to_the_main_chat` |
| L-UNT-012 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another`; `runs/tests.rs::a_run_is_never_started_for_an_agent_gone_or_without_the_feature` (a chat's run: T012) |
| L-UNT-028 | `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted` |
| L-UNT-029 | `runs/tests.rs::the_status_line_comes_from_the_record_alone`; `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` |
| L-UNT-045 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` (the kernel's half; a card's words: T013) |
| L-OTH-013 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another`; `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted` (the core's half for background runs; a chat's: T012) |
| L-OPS-050 | `runs/tests.rs::while_open_webui_cant_be_reached_results_wait_in_order` (the core's half; the doctor's: cli) |
| L-APR-041 | `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` (the goal's own state: T025) |
| L-CRD-024 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`; `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` (the order beside a schedule's focused card: T024) |
| L-RUN-001 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another` (the runtime's key: T012; Open WebUI's automations: its pin list) |
| L-RUN-002 | `runs/tests.rs::the_scheduler_runs_one_background_run_per_agent_and_never_beside_another` (a skipped time is the schedule's: T024) |
| L-RUN-004 | `runs/tests.rs::a_yes_to_an_ask_a_chats_run_waited_on_starts_one_run_in_that_chat` (the core's half: the run that asked holds the chat; the relay's note: T012) |
| L-RUN-010 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` (a runtime's embeds dropped: T012) |
| L-RUN-011 | `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` |
| L-RUN-015 | `runs/tests.rs::while_open_webui_cant_be_reached_results_wait_in_order`; `runs/tests.rs::a_chat_that_is_gone_or_not_the_owners_gives_way_to_the_main_chat` (a schedule keeping the main chat from then on: T024) |
| L-RUN-019 | `runs/tests.rs::no_notification_names_anything_of_the_call` |
| L-RUN-022 | `runs/tests.rs::a_run_past_its_time_is_cut_short_not_failed` |
| L-RUN-025 | `runs/tests.rs::an_agent_acts_only_in_a_run_of_its_own_in_progress` (the core's half; a goal's states: T025) |
| L-RUN-026 | `runs/tests.rs::a_goals_next_run_is_told_what_it_did_so_far_as_untrusted` (the core's half; posting at the goal's end: T025) |
| L-RUN-027 | `runs/tests.rs::a_change_an_earlier_run_of_the_goal_made_is_not_made_again` |
| L-RUN-030 | `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` (an approval; a site login: T023) |
| L-RUN-031 | `runs/tests.rs::runs_cut_off_by_a_restart_fail_once_and_never_run_again`; `runs/tests.rs::a_goal_that_asks_waits_and_its_follow_up_is_its_next_run` |
| L-RUN-032 | `runs/tests.rs::a_yes_to_an_ask_a_chats_run_waited_on_starts_one_run_in_that_chat`; `runs/tests.rs::a_declined_or_expired_ask_starts_nothing_and_its_notice_waits`; `runs/tests.rs::an_ask_answered_while_its_run_goes_on_starts_no_other`; `runs/tests.rs::a_schedules_follow_up_finishes_its_work_unless_a_later_run_has_started` (a login provided: T023) |
| L-RUN-033 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result` |
| L-RUN-034 | `runs/tests.rs::a_card_is_on_a_chats_reply_once_and_within_the_limit` |
| L-RUN-035 | `runs/tests.rs::a_show_is_never_refused_where_it_is_made_and_rides_on_the_result`; `runs/tests.rs::an_asks_outcome_and_a_session_given_back_are_each_a_notice_once` (a credential card's wait: T013, T023) |
| L-RUN-038 | `runs/tests.rs::the_status_line_comes_from_the_record_alone`; `runs/tests.rs::only_the_core_posts_a_result_into_the_owners_own_chat` (a goal's card: T025) |
| L-RUN-039 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-RUN-040 | `runs/tests.rs::every_call_of_a_background_run_is_an_entry_kept_from_the_audit_log` |
| L-RUN-041 | `runs/tests.rs::old_ended_runs_are_pruned_with_their_records_but_never_one_waiting_to_post` (goals: T025) |
| L-RUN-043 | `runs/tests.rs::a_run_is_never_started_for_an_agent_gone_or_without_the_feature` |
